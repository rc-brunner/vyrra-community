import UIKit
#if KEYBOARD_TESTING
@testable import Vyrra
#endif

class KeyboardViewController: UIInputViewController {
    private let containerStack = UIStackView()
    private let commandBar = UIStackView()
    private let vyrraButton = UIButton(type: .system)
    private static let voiceMark = UIImage(named: "VyrraMark", in: Bundle(for: KeyboardViewController.self), compatibleWith: nil)
        ?? UIImage(systemName: "waveform")
    private let dictationPanel = KeyboardDictationPanel()
    private let menuButton = UIButton(type: .system)
    private let keyboardShell = KeyboardTouchRegion()
    private let keyboardStack = UIStackView()
    private let guidanceBubble = UIView()
    private let guidanceLabel = UILabel()
    private var showsDictationPanel = false

    private var payload: KeyboardSharedPayload?
    private var pendingCommand: KeyboardSessionCommand?
    private var pollTimer: Timer?
    private var payloadObservation: KeyboardStoreObservation?
    private var keyButtons: [KeyboardKeyButton] = []
    private let keyPreview = KeyboardCharacterPreview()
    private var previewTouches: [(owner: ObjectIdentifier, key: KeyboardFeedbackButton)] = []
    private var previewDismissal: DispatchWorkItem?
    private var previewGeneration = 0
    private let letterOrder = KeyboardLetterOrder()
    private let alternateStrip = KeyboardAlternateStrip()
    private weak var alternateOwner: KeyboardKeyButton?
    private weak var heldShift: KeyboardKeyButton?
    private var usedShift = false
    private weak var heldPageKey: KeyboardKeyButton?
    private var pageOverlay: KeyboardTouchRegion?
    private var previousPageButtons: [KeyboardKeyButton] = []
    private var sourcePage: KeyboardMode?
    private var usedPageChord = false
    private var pageAfterRelease: KeyboardMode?
    private var activeKeyTouches = 0
    private var resettingTouches = false
    private var lastColorStyle: UIUserInterfaceStyle?
    private lazy var typingImpact = UIImpactFeedbackGenerator(style: .light)
    private var isTrackpadActive = false
    private var lastShiftTap: TimeInterval?
    private var manualShift = false
    private var documentID: UUID?
    private var inputType: UIKeyboardType = .default
    private var hasSharedContainer = true
    private var hasRenderedPayload = false
    private var keyboardMode: KeyboardMode = .letters
    private var shiftState: KeyboardShiftState = .lower
    private var showsInputModeSwitchKey = true
    private var lastRenderedKeyboardSignature = ""
    private var lastPayloadReadSignature: String?
    private var primaryAction: KeyboardPrimaryAction = .quickStart
    private var guidanceResetWorkItem: DispatchWorkItem?
    private var consumedAutomaticInsertionSessionIDs: Set<String> = []
    private var pendingSpaceTap: KeyboardSpaceTap?
    private let presenceID = UUID().uuidString
    private var lastPresenceWrite = Date.distantPast
    private var isKeyboardVisible = false
    private var appearance = KeyboardAppearancePreferences()
    private static let systemMajorVersion = ProcessInfo.processInfo.operatingSystemVersion.majorVersion
    private var layoutProfile = KeyboardPhoneLayout.regular
    private var rowMetrics: KeyboardRowMetrics {
        layoutProfile.rows(size: appearance.size, phone: traitCollection.userInterfaceIdiom == .phone,
                           os: Self.systemMajorVersion)
    }
    private var bottomConstraint: NSLayoutConstraint?
    private var sideConstraints: [NSLayoutConstraint] = []
    private var renderedCase: KeyboardShiftState?
    private var preferredHeightConstraint: NSLayoutConstraint?
    private var keyRowsHeightConstraint: NSLayoutConstraint?
    private let impactGenerator = UIImpactFeedbackGenerator(style: .light)

    override func loadView() {
        inputView = KeyboardInputView(frame: .zero, inputViewStyle: .keyboard)
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        showsInputModeSwitchKey = needsInputModeSwitchKey
        configureView()
        NotificationCenter.default.addObserver(self, selector: #selector(reduceMotionChanged),
            name: UIAccessibility.reduceMotionStatusDidChangeNotification, object: nil)
        if #available(iOS 17.0, *) {
            registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (controller: KeyboardViewController, _) in
                controller.refreshAppearance()
            }
        }
        recordDiagnostic(.keyboardAppeared, detail: "viewDidLoad")
        reloadPayload()
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        isKeyboardVisible = true
        payloadObservation = KeyboardStoreObservation(.payload) { [weak self] in
            guard let self, self.isKeyboardVisible, self.hasFullAccess else { return }
            self.reloadPayload()
        }
        publishPresence(force: true)
        recordDiagnostic(.keyboardAppeared, detail: "viewWillAppear")
        recordDiagnostic(.fullAccessState, detail: hasFullAccess ? "on" : "off")
        hasRenderedPayload = false
        synchronizeInputTraits()
        reloadPayload()
        startPolling()
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        isKeyboardVisible = false
        payloadObservation = nil
        publishPresence(force: true)
        stopPolling()
        applySurfaceTransition(animated: false)
        dictationPanel.waveform.activity = .idle
        cancelTypingGestures()
        dismissGuidance()
        pendingSpaceTap = nil
    }

    override func textDidChange(_ textInput: UITextInput?) {
        super.textDidChange(textInput)
        synchronizeInputTraits()
        updateColors()
    }

    override func selectionDidChange(_ textInput: UITextInput?) {
        super.selectionDidChange(textInput)
        if let pendingSpaceTap,
           pendingSpaceTap.expectedContextBeforeInput != textDocumentProxy.documentContextBeforeInput
            || pendingSpaceTap.expectedContextAfterInput != (textDocumentProxy.documentContextAfterInput ?? "")
            || textDocumentProxy.selectedText?.isEmpty == false {
            self.pendingSpaceTap = nil
        }
        manualShift = false
        synchronizeInputTraits()
    }

    private func synchronizeInputTraits() {
        guard !resettingTouches else { return }
        let newType = textDocumentProxy.keyboardType ?? .default
        if documentID != textDocumentProxy.documentIdentifier || inputType != newType {
            if documentID != nil { cancelTypingGestures() }
            documentID = textDocumentProxy.documentIdentifier
            inputType = newType
            keyboardMode = KeyboardInputPolicy.startsWithNumbers(newType) ? .symbols : .letters
            shiftState = .lower
            manualShift = false
            lastShiftTap = nil
            pendingSpaceTap = nil
        }
        showsInputModeSwitchKey = needsInputModeSwitchKey
        dictationPanel.inputModeButton.isHidden = !showsInputModeSwitchKey
        if shiftState != .locked, !manualShift {
            shiftState = KeyboardInputPolicy.capitalizes(
                textDocumentProxy.autocapitalizationType ?? .sentences,
                before: textDocumentProxy.documentContextBeforeInput,
                hasText: textDocumentProxy.hasText
            ) ? .upper : .lower
        }
        rebuildKeyboardRowsIfNeeded()
    }

    private func refreshAppearance() {
        lastRenderedKeyboardSignature = ""
        rebuildKeyboardRowsIfNeeded(force: true)
        updateColors()
    }

    private func configureView() {
        view.backgroundColor = palette.background
        view.clipsToBounds = true

        let height = view.heightAnchor.constraint(equalToConstant: rowMetrics.contentHeight)
        preferredHeightConstraint = height
        height.priority = .required
        height.isActive = true

        containerStack.axis = .vertical
        containerStack.spacing = KeyboardGeometry.sectionGap
        containerStack.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(containerStack)

        sideConstraints = [
            containerStack.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: KeyboardGeometry.horizontalInset),
            view.trailingAnchor.constraint(equalTo: containerStack.trailingAnchor, constant: KeyboardGeometry.horizontalInset)
        ]
        let bottom = containerStack.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -rowMetrics.bottom)
        bottomConstraint = bottom
        NSLayoutConstraint.activate(sideConstraints + [
            containerStack.topAnchor.constraint(equalTo: view.topAnchor, constant: KeyboardGeometry.topInset),
            bottom
        ])

        configureCommandBar()
        containerStack.addArrangedSubview(commandBar)

        configureKeyboardShell()
        (view as? KeyboardInputView)?.typingRegion = keyboardShell
        containerStack.addArrangedSubview(keyboardShell)
        configureDictationPanel()
        configureGuidanceBubble()

        keyPreview.isHidden = true
        keyPreview.isUserInteractionEnabled = false
        keyPreview.isAccessibilityElement = false
        keyPreview.accessibilityIdentifier = "key-character-preview"
        keyPreview.textAlignment = .center
        keyPreview.font = .systemFont(ofSize: 32)
        keyPreview.backgroundColor = .clear
        keyPreview.isOpaque = false
        keyPreview.layer.shadowColor = UIColor.black.cgColor
        keyPreview.layer.shadowOpacity = 0
        keyPreview.layer.shadowRadius = 2
        keyPreview.layer.shadowOffset = CGSize(width: 0, height: 1)
        view.addSubview(keyPreview)
        alternateStrip.isHidden = true
        view.addSubview(alternateStrip)
        rebuildKeyboardRowsIfNeeded(force: true)
        updateColors()
    }

    override func viewWillLayoutSubviews() {
        super.viewWillLayoutSubviews()
        let width = view.bounds.width
        guard width > 0 else { return }
        let profile = KeyboardPhoneLayout.profile(
            width: width, phone: traitCollection.userInterfaceIdiom == .phone,
            systemMajorVersion: Self.systemMajorVersion
        )
        let screen = view.window?.windowScene?.screen.bounds.size
        let landscapeWidth = screen.map { max($0.width, $0.height) } ?? width
        let inset = profile.sideInset(width: width, screenWidth: landscapeWidth)
        for constraint in sideConstraints where constraint.constant != inset { constraint.constant = inset }
        guard profile != layoutProfile else { return }
        cancelTypingGestures()
        layoutProfile = profile
        updateSizeConstraints()
        rebuildKeyboardRowsIfNeeded(force: true)
    }

    private func updateSizeConstraints() {
        preferredHeightConstraint?.constant = rowMetrics.contentHeight
        keyRowsHeightConstraint?.constant = rowMetrics.rowsHeight
        keyboardStack.spacing = rowMetrics.gap
        bottomConstraint?.constant = -rowMetrics.bottom
    }

    private func configureCommandBar() {
        commandBar.axis = .horizontal
        commandBar.alignment = .center
        commandBar.spacing = 8
        commandBar.heightAnchor.constraint(equalToConstant: KeyboardGeometry.commandBarHeight).isActive = true

        configureIconButton(vyrraButton, size: KeyboardGeometry.primaryControlSize)
        vyrraButton.configuration?.image = Self.voiceMark
        vyrraButton.configurationUpdateHandler = { button in
            guard let icon = button.imageView else { return }
            let pressed = button.isHighlighted && !UIAccessibility.isReduceMotionEnabled
            let scale = pressed ? CGAffineTransform(scaleX: 0.94, y: 0.94) : .identity
            guard icon.transform != scale else { return }
            if UIAccessibility.isReduceMotionEnabled {
                icon.transform = .identity
            } else {
                UIView.animate(withDuration: pressed ? 0.08 : 0.16, delay: 0,
                    options: [.beginFromCurrentState, .allowUserInteraction, .curveEaseOut]) {
                    icon.transform = scale
                }
            }
        }
        vyrraButton.accessibilityLabel = "How to start Vyrra dictation"
        vyrraButton.accessibilityHint = "Shows how to start a recording and return to this keyboard."
        vyrraButton.addAction(UIAction { [weak self] _ in
            self?.prepareImpact()
        }, for: .touchDown)
        vyrraButton.addAction(UIAction { [weak self] _ in
            self?.handleVyrraButton()
        }, for: .touchUpInside)

        configureIconButton(menuButton, size: KeyboardGeometry.secondaryControlSize)
        menuButton.configuration?.image = UIImage(systemName: "line.3.horizontal")
        menuButton.accessibilityLabel = "Vyrra keyboard menu"
        menuButton.showsMenuAsPrimaryAction = true

        commandBar.addArrangedSubview(vyrraButton)
        commandBar.addArrangedSubview(UIView())
        commandBar.addArrangedSubview(menuButton)
    }

    private func configureDictationPanel() {
        dictationPanel.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(dictationPanel)
        NSLayoutConstraint.activate([
            dictationPanel.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            dictationPanel.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            dictationPanel.topAnchor.constraint(equalTo: view.topAnchor),
            dictationPanel.bottomAnchor.constraint(equalTo: view.bottomAnchor)
        ])
        for (button, command) in [(dictationPanel.cancelButton, KeyboardSessionCommandType.cancel),
                                  (dictationPanel.finishButton, .finish)] {
            button.addAction(UIAction { [weak self] _ in self?.prepareImpact() }, for: .touchDown)
            button.addAction(UIAction { [weak self] _ in
                guard let self, self.showsDictationPanel, self.primaryAction == .finish,
                      let session = self.payload?.session else { return }
                self.dismissGuidance()
                self.requestSessionCommand(command, session: session)
            }, for: .touchUpInside)
        }
        dictationPanel.inputModeButton.isHidden = !showsInputModeSwitchKey
        dictationPanel.inputModeButton.addTarget(self, action: #selector(handleInputModeList(from:with:)), for: .allTouchEvents)
        dictationPanel.accessibilityElementsHidden = true
        dictationPanel.isUserInteractionEnabled = false
        applySurfaceTransition(animated: false)
    }

    private func setDictationPanelVisible(_ visible: Bool, animated: Bool) {
        guard visible != showsDictationPanel else { return }
        showsDictationPanel = visible
        containerStack.isUserInteractionEnabled = !visible
        containerStack.accessibilityElementsHidden = visible
        dictationPanel.isUserInteractionEnabled = visible
        dictationPanel.accessibilityElementsHidden = !visible
        if visible {
            cancelTypingGestures()
            pendingSpaceTap = nil
        }
        applySurfaceTransition(animated: animated)
    }

    private func applySurfaceTransition(animated: Bool) {
        let visible = showsDictationPanel
        let reduceMotion = dictationPanel.waveform.reduceMotionEnabled()
        containerStack.isHidden = false
        dictationPanel.isHidden = false
        let layout = {
            self.containerStack.alpha = visible ? 0 : 1
            self.containerStack.transform = visible && !reduceMotion ? CGAffineTransform(translationX: 0, y: 24) : .identity
            self.dictationPanel.alpha = visible ? 1 : 0
            self.dictationPanel.transform = visible || reduceMotion ? .identity : CGAffineTransform(translationX: 0, y: 12)
        }
        let settle = { [weak self] in
            guard let self, self.showsDictationPanel == visible else { return }
            self.containerStack.isHidden = visible
            self.dictationPanel.isHidden = !visible
            if !visible { self.dictationPanel.waveform.activity = .idle }
            if self.isKeyboardVisible, UIAccessibility.isVoiceOverRunning {
                UIAccessibility.post(notification: .layoutChanged, argument: visible ? self.dictationPanel.finishButton : self.vyrraButton)
            }
        }
        if animated, !reduceMotion, isKeyboardVisible, view.window != nil {
            UIView.animate(withDuration: 0.28, delay: 0,
                           options: [.beginFromCurrentState, .allowUserInteraction, .curveEaseInOut],
                           animations: layout) { finished in if finished { settle() } }
        } else {
            containerStack.layer.removeAllAnimations()
            dictationPanel.layer.removeAllAnimations()
            UIView.performWithoutAnimation(layout)
            settle()
        }
    }

    @objc private func reduceMotionChanged() {
        if previewTouches.isEmpty { clearCharacterPreview() }
        applySurfaceTransition(animated: false)
    }

    private func configureGuidanceBubble() {
        guidanceBubble.isHidden = true
        guidanceBubble.translatesAutoresizingMaskIntoConstraints = false
        guidanceBubble.layer.cornerRadius = KeyboardGeometry.cornerRadius
        guidanceBubble.layer.cornerCurve = .continuous
        guidanceBubble.layoutMargins = UIEdgeInsets(top: 7, left: 10, bottom: 7, right: 10)
        guidanceBubble.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(dismissGuidance)))
        view.addSubview(guidanceBubble)

        guidanceLabel.translatesAutoresizingMaskIntoConstraints = false
        guidanceLabel.accessibilityIdentifier = "keyboard-guidance"
        guidanceLabel.font = .systemFont(ofSize: 12, weight: .medium)
        guidanceLabel.numberOfLines = 0
        guidanceBubble.addSubview(guidanceLabel)
        let margins = guidanceBubble.layoutMarginsGuide
        NSLayoutConstraint.activate([
            guidanceBubble.leadingAnchor.constraint(equalTo: vyrraButton.leadingAnchor),
            guidanceBubble.topAnchor.constraint(equalTo: vyrraButton.bottomAnchor, constant: 4),
            guidanceBubble.trailingAnchor.constraint(lessThanOrEqualTo: commandBar.trailingAnchor),
            guidanceLabel.leadingAnchor.constraint(equalTo: margins.leadingAnchor),
            guidanceLabel.trailingAnchor.constraint(equalTo: margins.trailingAnchor),
            guidanceLabel.topAnchor.constraint(equalTo: margins.topAnchor),
            guidanceLabel.bottomAnchor.constraint(equalTo: margins.bottomAnchor)
        ])
    }

    private func configureIconButton(_ button: UIButton, size: CGFloat) {
        var configuration = UIButton.Configuration.filled()
        configuration.cornerStyle = .capsule
        configuration.contentInsets = .zero
        configuration.preferredSymbolConfigurationForImage = UIImage.SymbolConfiguration(
            pointSize: size == KeyboardGeometry.primaryControlSize ? 24 : 20,
            weight: .semibold
        )
        button.configuration = configuration
        button.layer.cornerRadius = size / 2
        button.layer.cornerCurve = .continuous
        button.widthAnchor.constraint(equalToConstant: size).isActive = true
        button.heightAnchor.constraint(equalToConstant: size).isActive = true
        button.imageView?.contentMode = .scaleAspectFit
    }

    private func configureKeyboardShell() {
        keyboardShell.translatesAutoresizingMaskIntoConstraints = false
        let shellHeight = keyboardShell.heightAnchor.constraint(equalToConstant: rowMetrics.rowsHeight)
        keyRowsHeightConstraint = shellHeight
        shellHeight.priority = .required
        shellHeight.isActive = true
        keyboardShell.setContentCompressionResistancePriority(.required, for: .vertical)
        keyboardShell.setContentHuggingPriority(.required, for: .vertical)

        keyboardStack.axis = .vertical
        keyboardStack.distribution = .fill
        keyboardStack.spacing = rowMetrics.gap
        keyboardStack.translatesAutoresizingMaskIntoConstraints = false
        keyboardShell.addSubview(keyboardStack)

        NSLayoutConstraint.activate([
            keyboardStack.leadingAnchor.constraint(equalTo: keyboardShell.leadingAnchor),
            keyboardStack.trailingAnchor.constraint(equalTo: keyboardShell.trailingAnchor),
            keyboardStack.topAnchor.constraint(equalTo: keyboardShell.topAnchor),
            keyboardStack.bottomAnchor.constraint(equalTo: keyboardShell.bottomAnchor)
        ])
    }

    private func startPolling() {
        stopPolling()
        let timer = Timer(timeInterval: 0.5, repeats: true) { [weak self] _ in
            self?.reloadPayload()
        }
        pollTimer = timer
        RunLoop.main.add(timer, forMode: .common)
    }

    private func stopPolling() {
        pollTimer?.invalidate()
        pollTimer = nil
    }

    /// Whether the App Group is reachable, and its payload. Tests override this
    /// to render session states without touching the shared container.
    func readSharedPayload() -> (hasSharedContainer: Bool, payload: KeyboardSharedPayload?) {
        let hasSharedContainer = hasFullAccess && KeyboardSharedStore.defaultContainerURL() != nil
        return (hasSharedContainer, hasSharedContainer ? try? KeyboardSharedStore.read() : nil)
    }

    func writeSharedCommand(_ command: KeyboardSessionCommand) throws {
        try KeyboardSharedStore.writeCommand(command)
    }

    func reloadPayload() {
        publishPresence()
        reloadAppearance()
        let previousContainer = hasSharedContainer
        let previousPayload = payload
        let previousCommand = pendingCommand
        let (newHasSharedContainer, newPayload) = readSharedPayload()
        hasSharedContainer = newHasSharedContainer
        payload = newPayload
        let session = effectiveSession(newPayload?.session ?? .ready())
        let confirmedAction = KeyboardPrimaryActionResolver.action(for: session, activation: newPayload?.activation)
        let guidance = reconcilePendingCommand(for: session, confirmedAction: confirmedAction)
        let action = pendingCommand == nil ? confirmedAction : .wait
        recordPayloadReadIfNeeded()

        guard !hasRenderedPayload || previousContainer != newHasSharedContainer
            || previousPayload != newPayload || previousCommand != pendingCommand || action != primaryAction
        else { return }
        let animated = hasRenderedPayload
        hasRenderedPayload = true
        renderPayload(animated: animated)
        if let guidance { showGuidance(guidance) }
    }

    private func publishPresence(force: Bool = false) {
        guard hasFullAccess else { return }
        let now = Date()
        guard force || now.timeIntervalSince(lastPresenceWrite) >= 2 else { return }
        lastPresenceWrite = now
        try? KeyboardSharedStore.writePresence(KeyboardPresencePayload(
            id: presenceID, isVisible: isKeyboardVisible, updatedAt: now
        ))
    }

    func readKeyboardAppearance() -> KeyboardAppearancePreferences? { try? KeyboardSharedStore.readAppearance() }
    func playTypingImpact() { typingImpact.impactOccurred(intensity: 0.4); typingImpact.prepare() }

    private func reloadAppearance() {
        guard let newAppearance = readKeyboardAppearance(), newAppearance != appearance else { return }
        let resized = newAppearance.size != appearance.size || newAppearance.textSize != appearance.textSize
        if (!newAppearance.showsCharacterPreview || !newAppearance.showsControlPreview) { clearCharacterPreview() }
        appearance = newAppearance
        if appearance.playsTypingHaptics { typingImpact.prepare() }
        guard resized else { return }
        updateSizeConstraints()
        guidanceLabel.font = .systemFont(ofSize: 12 * appearance.textSize.scale, weight: .medium)
        rebuildKeyboardRowsIfNeeded(force: true)
        view.setNeedsLayout()
    }

    private func recordPayloadReadIfNeeded() {
        let sessionState = payload?.session?.state.rawValue ?? "none"
        let readinessState = payload?.session?.voiceReadiness?.state.rawValue ?? "unknown"
        let hasDraft = normalized(payload?.latestDraft) == nil ? "noDraft" : "draft"
        let shortcutCount = payload?.shortcuts.count ?? 0
        let tone = payload?.polishingMode?.rawValue ?? "unknown"
        let signature = "\(hasSharedContainer)-\(sessionState)-\(readinessState)-\(hasDraft)-\(shortcutCount)-\(tone)"
        guard signature != lastPayloadReadSignature else { return }
        lastPayloadReadSignature = signature
        recordDiagnostic(.payloadRead, detail: signature)
    }

    private func renderPayload(animated: Bool = true) {
        let session = effectiveSession(payload?.session ?? .ready())
        let displayState: KeyboardSessionState = switch pendingCommand?.type {
        case .start: .opening
        case .finish: .processing
        default: session.state
        }
        let action = pendingCommand == nil
            ? KeyboardPrimaryActionResolver.action(for: session, activation: payload?.activation)
            : .wait
        if action != primaryAction { dismissGuidance() }
        primaryAction = action

        // Enter only on confirmed capture. An old payload after a finish/cancel
        // tap must not bring back the keys or re-enable the other button.
        let inPhrase = session.state == .listening || session.state == .paused
        let endingPhrase = pendingCommand?.type == .finish || pendingCommand?.type == .cancel
        let finishing = session.state == .processing && showsDictationPanel
        let showPanel = hasSharedContainer && (inPhrase || endingPhrase || finishing)
        if showPanel {
            dictationPanel.update(for: session.state, pending: pendingCommand?.type)
        }
        if !showPanel {
            configureVyrraButton(for: displayState)
            menuButton.menu = keyboardMenu(for: session, displayState: displayState)
        }
        setDictationPanelVisible(showPanel, animated: animated)
        rebuildKeyboardRowsIfNeeded()
        updateColors()
        consumeAutomaticInsertionIfNeeded(session)
    }

    private func configureVyrraButton(for state: KeyboardSessionState) {
        let icon: UIImage?
        vyrraButton.accessibilityValue = primaryAction == .start ? "Microphone on" : nil
        switch primaryAction {
        case .start:
            icon = Self.voiceMark
            vyrraButton.accessibilityLabel = "Start Vyrra dictation"
            vyrraButton.accessibilityHint = "Starts a phrase in your active keyboard session."
        case .quickStart:
            icon = Self.voiceMark
            vyrraButton.accessibilityLabel = !hasSharedContainer
                ? "Set up Vyrra keyboard"
                : "How to start Vyrra dictation"
            vyrraButton.accessibilityHint = hasSharedContainer
                ? "Shows how to start a recording and return to this keyboard."
                : "Opens Settings. Full Access enables local session status and insertion."
        case .attention:
            icon = UIImage(systemName: "exclamationmark")
            vyrraButton.accessibilityLabel = "Vyrra needs attention"
            vyrraButton.accessibilityHint = "Open Vyrra from the Home Screen to resolve the last dictation."
        case .finish:
            icon = UIImage(systemName: "checkmark")
            vyrraButton.accessibilityLabel = "Finish Vyrra dictation"
            vyrraButton.accessibilityHint = "Finishes this recording and prepares the text."
        case .insertResult:
            icon = UIImage(systemName: "arrow.down.doc")
            vyrraButton.accessibilityLabel = "Insert Vyrra result"
            vyrraButton.accessibilityHint = "Inserts the completed dictation at the cursor."
        case .wait:
            icon = state == .opening || state == .warming ? Self.voiceMark : UIImage(systemName: "ellipsis")
            switch state {
            case .opening:
                vyrraButton.accessibilityLabel = "Vyrra is starting dictation"
                vyrraButton.accessibilityHint = "Wait for Vyrra to start listening."
            case .warming:
                vyrraButton.accessibilityLabel = "Vyrra is preparing voice"
                vyrraButton.accessibilityHint = "Keep Vyrra open. This can take a minute or two."
            default:
                vyrraButton.accessibilityLabel = "Vyrra is preparing text"
                vyrraButton.accessibilityHint = "Your dictation will appear when it is ready."
            }
        }

        if vyrraButton.configuration?.image != icon {
            UIView.performWithoutAnimation { vyrraButton.configuration?.image = icon }
        }
    }

    private func keyboardMenu(for session: KeyboardSessionPayload, displayState: KeyboardSessionState) -> UIMenu {
        var actions: [UIMenuElement] = []

        if payload?.activation?.isCurrent() == true {
            actions.append(UIAction(title: "Stop Keyboard Session", image: UIImage(systemName: "mic.slash")) { [weak self] _ in
                self?.requestSessionCommand(.endKeyboardSession, session: session)
            })
        }

        if normalized(payload?.latestDraft) != nil {
            actions.append(UIAction(title: "Insert Last Draft", image: UIImage(systemName: "arrow.down.doc")) { [weak self] _ in
                self?.insertLastDraft()
            })
        }

        for shortcut in usableShortcuts {
            let trigger = normalized(shortcut.trigger) ?? "Shortcut"
            actions.append(UIAction(title: trigger, image: UIImage(systemName: "text.badge.plus")) { [weak self] _ in
                guard let self, let text = self.normalized(shortcut.body) else { return }
                self.impact()
                self.recordDiagnostic(.shortcutTapped, detail: "insert")
                self.textDocumentProxy.insertText(text)
            })
        }

        if let stateAction = sessionStateAction(for: displayState, errorText: session.errorText) {
            actions.append(stateAction)
        }

        if !hasSharedContainer {
            actions.append(UIAction(
                title: "Full Access Off",
                image: UIImage(systemName: "lock"),
                attributes: .disabled
            ) { _ in })
        }

        actions.append(UIAction(title: "Hide Keyboard", image: UIImage(systemName: "keyboard.chevron.compact.down")) { [weak self] _ in
            self?.dismissKeyboard()
        })

        return UIMenu(children: actions)
    }

    private func sessionStateAction(for state: KeyboardSessionState, errorText: String?) -> UIAction? {
        let title: String
        let image: String

        switch state {
        case .opening, .warming:
            title = "Preparing in Vyrra"
            image = "hourglass"
        case .listening:
            title = "Listening in Vyrra"
            image = "waveform"
        case .paused:
            title = "Paused in Vyrra"
            image = "pause"
        case .processing:
            title = "Processing in Vyrra"
            image = "ellipsis"
        case .error:
            title = normalized(errorText) ?? "Vyrra Needs Attention"
            image = "exclamationmark.circle"
        case .ready, .insertReady, .inserted:
            return nil
        }

        return UIAction(title: title, image: UIImage(systemName: image), attributes: .disabled) { _ in }
    }

    private func handleVyrraButton() {
        dismissGuidance()
        let session = effectiveSession(payload?.session ?? .ready())
        let action = pendingCommand == nil
            ? KeyboardPrimaryActionResolver.action(for: session, activation: payload?.activation)
            : .wait
        switch action {
        case .start:
            requestSessionCommand(.start, session: session)
        case .quickStart:
            impact()
            if hasSharedContainer {
                recordDiagnostic(.primaryTapped, detail: "quickStartGuide")
                showGuidance("Open Vyrra or run Start Dictation")
            } else {
                recordDiagnostic(.primaryTapped, detail: "settings")
                openKeyboardSettings()
            }
        case .attention:
            impact()
            recordDiagnostic(.primaryTapped, detail: "attention")
            showGuidance("Open Vyrra to continue")
        case .finish:
            requestSessionCommand(.finish, session: session)
        case .insertResult:
            impact()
            guard let text = normalized(session.resultText) else { return }
            guard markSessionInserted(session) else {
                showGuidance("Couldn’t insert text. Try again.")
                return
            }
            if let sessionID = normalized(session.sessionID) {
                consumedAutomaticInsertionSessionIDs.insert(sessionID)
            }
            textDocumentProxy.insertText(text)
            recordDiagnostic(.insertTapped, detail: "session")
        case .wait:
            break
        }
    }

    private func openKeyboardSettings() {
        recordDiagnostic(.openAppRequested, detail: "settings")

        guard let url = URL(string: UIApplication.openSettingsURLString),
              let extensionContext
        else {
            recordDiagnostic(.openAppFailed, detail: "settings:unavailable")
            showGuidance("Turn on Full Access in Settings")
            return
        }

        extensionContext.open(url) { [weak self] didOpen in
            DispatchQueue.main.async {
                guard let self else { return }
                if didOpen {
                    self.recordDiagnostic(.openAppSucceeded, detail: "settings")
                } else {
                    self.recordDiagnostic(.openAppFailed, detail: "settings:denied")
                    self.showGuidance("Turn on Full Access in Settings")
                }
            }
        }
    }

    private func showGuidance(_ message: String) {
        guidanceResetWorkItem?.cancel()
        guidanceLabel.text = message
        guidanceBubble.isHidden = false
        UIAccessibility.post(
            notification: .announcement,
            argument: message
        )

        let workItem = DispatchWorkItem { [weak self] in
            self?.dismissGuidance()
        }
        guidanceResetWorkItem = workItem
        DispatchQueue.main.asyncAfter(deadline: .now() + 6, execute: workItem)
    }

    @objc private func dismissGuidance() {
        guidanceResetWorkItem?.cancel()
        guidanceResetWorkItem = nil
        guidanceBubble.isHidden = true
    }

    private func insertLastDraft() {
        guard let text = normalized(payload?.latestDraft) else { return }
        impact()
        textDocumentProxy.insertText(text)
        recordDiagnostic(.insertTapped, detail: "latest")
    }

    private func requestSessionCommand(
        _ commandType: KeyboardSessionCommandType,
        session: KeyboardSessionPayload
    ) {
        guard pendingCommand == nil else { return }
        let isDictationTap = commandType != .endKeyboardSession
        let now = Date()
        let command = KeyboardSessionCommand(
            type: commandType,
            requestedAt: now,
            sessionID: commandType == .start || commandType == .endKeyboardSession
                ? payload?.activation?.id : session.sessionID,
            expiresAt: isDictationTap ? now.addingTimeInterval(VyrraSessionPolicy.keyboardTapResponseWindow) : nil
        )
        do {
            try writeSharedCommand(command)
            recordDiagnostic(.commandWriteSucceeded, detail: commandType.rawValue)
        } catch {
            recordDiagnostic(.commandWriteFailed, detail: commandType.rawValue)
            showGuidance("Couldn’t reach Vyrra. Try again.")
            return
        }

        if isDictationTap {
            pendingCommand = command
            renderPayload()
        }
    }

    private func reconcilePendingCommand(
        for session: KeyboardSessionPayload,
        confirmedAction: KeyboardPrimaryAction
    ) -> String? {
        guard let command = pendingCommand else { return nil }
        let isStarting = command.type == .start
        let acknowledgment = payload?.commandAcknowledgment
        let accepted = acknowledgment?.commandID == command.id ? acknowledgment?.accepted : nil
        let matchesPreviousState = isStarting
            ? (confirmedAction == .start || (session.state == .opening && accepted == true))
                && payload?.activation?.id == command.sessionID
            : confirmedAction == .finish && session.sessionID == command.sessionID
        guard hasSharedContainer, payload == nil || matchesPreviousState else {
            pendingCommand = nil
            if hasSharedContainer, command.type == .finish, accepted == true,
               session.sessionID == command.sessionID,
               [.processing, .insertReady, .inserted].contains(session.state) {
                playFinishFeedback()
            }
            return nil
        }

        // Accepting a start can precede microphone readiness. Wait for an actual
        // phase change and let older snapshots leave the pending UI in place.
        let deadline = accepted == true
            ? command.requestedAt.addingTimeInterval(VyrraSessionPolicy.openingStaleInterval)
            : command.expiresAt ?? command.requestedAt
        guard accepted == false || Date() >= deadline else { return nil }
        pendingCommand = nil
        switch command.type {
        case .start: return "Couldn’t start. Try again."
        case .cancel: return "Couldn’t cancel. Try again."
        default: return "Couldn’t finish. Try again."
        }
    }

    func playFinishFeedback() {
        guard isKeyboardVisible else { return }
        // The containing app plays the release sound at the end of capture.
        impact()
    }

    private func rebuildKeyboardRowsIfNeeded(force: Bool = false) {
        guard activeKeyTouches == 0, pageOverlay == nil else { return }
        let signature = "\(keyboardMode)-\(inputType.rawValue)-\(showsInputModeSwitchKey)-\(traitCollection.userInterfaceStyle)-\(textDocumentProxy.keyboardAppearance?.rawValue ?? 0)-\(textDocumentProxy.returnKeyType?.rawValue ?? 0)-\(appearance.size)-\(appearance.textSize)-\(layoutProfile)"
        guard force || signature != lastRenderedKeyboardSignature else {
            refreshKeyFaces()
            return
        }
        lastRenderedKeyboardSignature = signature
        renderedCase = nil

        keyboardStack.arrangedSubviews.forEach { view in
            keyboardStack.removeArrangedSubview(view)
            view.removeFromSuperview()
        }

        keyButtons.removeAll()
        populateRows(in: keyboardStack)
        refreshKeyFaces()
    }

    /// UIKit can report new host traits after every keystroke. Keep the physical
    /// controls (and the finger that owns each one) when only their labels change.
    private func refreshKeyFaces() {
        let state = displayShiftState
        let changesCase = renderedCase != state
        let enablesReturn = textDocumentProxy.enablesReturnKeyAutomatically != true || textDocumentProxy.hasText
        renderedCase = state
        UIView.performWithoutAnimation {
            for key in keyButtons {
                switch key.kind {
                case .text(let raw) where changesCase || raw == "'" || raw == "\"":
                    let title = keyTitle(for: raw)
                    key.previewText = title
                    if !isTrackpadActive && key.configuration?.title != title { key.configuration?.title = title }
                case .shift where changesCase:
                    let symbol = state == .locked ? "capslock.fill" : state.isUpper ? "shift.fill" : "shift"
                    key.configuration?.image = UIImage(systemName: symbol)
                    key.configuration?.baseBackgroundColor = state.isUpper ? palette.key : palette.control
                    key.accessibilityValue = state == .locked ? "Caps Lock on" : state.isUpper ? "Uppercase" : "Lowercase"
                case .return where key.isEnabled != enablesReturn: key.isEnabled = enablesReturn
                default: break
                }
            }
        }
    }

    private var displayShiftState: KeyboardShiftState { heldShift != nil && shiftState != .locked ? .upper : shiftState }

    /// Keep UIKit touch ownership on the original page key. The newly visible
    /// page then answers a drag or a second finger without dropping either touch.
    private func showHeldPage(from owner: KeyboardKeyButton, title: String) {
        guard pageOverlay == nil else { return }
        let target: KeyboardMode, mirror: String
        switch (keyboardMode, title) {
        case (.letters, "123"): (target, mirror) = (.symbols, "ABC")
        case (.symbols, "ABC"), (.alternateSymbols, "ABC"): (target, mirror) = (.letters, "123")
        case (.symbols, "#+="): (target, mirror) = (.alternateSymbols, "123")
        // On the alternate-symbol page the native 123 commits on release.
        // Sliding from it still chooses the character currently shown.
        default: return
        }
        sourcePage = keyboardMode
        heldPageKey = owner; usedPageChord = false; pageAfterRelease = nil
        let overlay = KeyboardTouchRegion(frame: keyboardShell.bounds)
        overlay.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        overlay.backgroundColor = palette.background
        let stack = UIStackView(frame: overlay.bounds)
        stack.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        stack.axis = .vertical; stack.spacing = keyboardStack.spacing
        previousPageButtons = keyButtons; keyButtons = []
        keyboardMode = target; pageOverlay = overlay
        populateRows(in: stack)
        overlay.addSubview(stack); keyboardShell.addSubview(overlay)
        keyboardStack.accessibilityElementsHidden = true
        overlay.layoutIfNeeded(); stack.layoutIfNeeded()
        owner.feedbackMirror = keyButtons.first {
            if case .modeSwitch(let title) = $0.kind { return title == mirror }; return false
        }
    }

    private func finishPageIfPossible() {
        guard activeKeyTouches == 0, let mode = pageAfterRelease, let overlay = pageOverlay else { return }
        heldPageKey?.feedbackMirror = nil
        overlay.removeFromSuperview()
        keyboardStack.accessibilityElementsHidden = false
        keyButtons = previousPageButtons; previousPageButtons = []
        pageOverlay = nil; heldPageKey = nil; pageAfterRelease = nil; sourcePage = nil
        keyboardMode = mode
        rebuildKeyboardRowsIfNeeded()
    }



    private var keyRows: [KeyboardRowSpec] {
        switch keyboardMode {
        case .letters:
            return [
                KeyboardRowSpec(
                    keys: "qwertyuiop".map { .text(String($0)) },
                    height: KeyboardGeometry.letterKeyHeight
                ),
                KeyboardRowSpec(
                    keys: "asdfghjkl".map { .text(String($0)) },
                    referenceUnitCount: 10,
                    height: KeyboardGeometry.letterKeyHeight
                ),
                KeyboardRowSpec(keys: [
                    KeySpec(kind: .shift, width: 1.25),
                    .text("z"),
                    .text("x"),
                    .text("c"),
                    .text("v"),
                    .text("b"),
                    .text("n"),
                    .text("m"),
                    KeySpec(kind: .delete, width: 1.25)
                ], height: KeyboardGeometry.letterKeyHeight, letterControls: true),
                KeyboardRowSpec(keys: bottomRow(modeTitle: "123"))
            ]
        case .symbols:
            return [
                KeyboardRowSpec(
                    keys: "1234567890".map { .text(String($0)) },
                    height: KeyboardGeometry.compactKeyHeight
                ),
                KeyboardRowSpec(
                    keys: ["-", "/", ":", ";", "(", ")", "$", "&", "@", "\""].map { .text($0) },
                    height: KeyboardGeometry.compactKeyHeight
                ),
                KeyboardRowSpec(keys: [
                    KeySpec(kind: .modeSwitch("#+="), width: 1.25),
                    .text("."),
                    .text(","),
                    .text("?"),
                    .text("!"),
                    .text("'"),
                    KeySpec(kind: .delete, width: 1.25)
                ]),
                KeyboardRowSpec(keys: bottomRow(modeTitle: "ABC"))
            ]
        case .alternateSymbols:
            return [
                KeyboardRowSpec(
                    keys: ["[", "]", "{", "}", "#", "%", "^", "*", "+", "="].map { .text($0) },
                    height: KeyboardGeometry.compactKeyHeight
                ),
                KeyboardRowSpec(
                    keys: ["_", "\\", "|", "~", "<", ">", "€", "£", "¥", "•"].map { .text($0) },
                    height: KeyboardGeometry.compactKeyHeight
                ),
                KeyboardRowSpec(keys: [
                    KeySpec(kind: .modeSwitch("123"), width: 1.25),
                    .text("."),
                    .text(","),
                    .text("?"),
                    .text("!"),
                    .text("'"),
                    KeySpec(kind: .delete, width: 1.25)
                ]),
                KeyboardRowSpec(keys: bottomRow(modeTitle: "ABC"))
            ]
        }
    }

    private func bottomRow(modeTitle: String) -> [KeySpec] {
        let outer: CGFloat = layoutProfile.isLandscape ? 2 : 2.5
        var row: [KeySpec] = [KeySpec(kind: .modeSwitch(modeTitle), width: showsInputModeSwitchKey ? outer / 2 : outer)]
        if showsInputModeSwitchKey {
            row.append(KeySpec(kind: .globe, width: outer / 2))
        }
        let usesAddressKeys = inputType == .emailAddress || inputType == .URL
        row.append(KeySpec(kind: .space, width: 10 - 2 * outer - (usesAddressKeys ? 2 : 0)))
        if usesAddressKeys {
            row.append(.text(inputType == .emailAddress ? "@" : "/", width: 1))
            row.append(.text(".", width: 1))
        }
        row.append(KeySpec(kind: .return, width: outer))
        return row
    }

    private func populateRows(in stack: UIStackView) {
        for (index, row) in keyRows.enumerated() {
            let keys = makeKeyRow(row, action: index == 3)
            stack.addArrangedSubview(keys)
            if index == 2 { stack.setCustomSpacing(rowMetrics.actionGap, after: keys) }
        }
    }

    private func makeKeyRow(_ rowSpec: KeyboardRowSpec, action: Bool) -> KeyboardKeyRowView {
        KeyboardKeyRowView(
            buttons: rowSpec.keys.map { (makeKeyButton($0, faceRise: action ? rowMetrics.actionFaceRise : 0), $0.width) },
            referenceUnitCount: rowSpec.referenceUnitCount,
            height: action ? rowMetrics.action : rowMetrics.letter,
            letterControls: rowSpec.letterControls,
            actionCells: action,
            symbolControls: traitCollection.userInterfaceIdiom == .phone && appearance.size == .standard
                && !layoutProfile.isLandscape && rowSpec.keys.count == 7 && keyboardMode != .letters
        )
    }

    private func makeKeyButton(_ spec: KeySpec, faceRise: CGFloat) -> UIButton {
        let isGlobe: Bool = { if case .globe = spec.kind { return true }; return false }()
        let button: KeyboardFeedbackButton = isGlobe ? KeyboardGlobeButton(type: .custom) : KeyboardKeyButton(type: .custom)
        button.faceRise = faceRise
        button.pressedInk = colorStyle == .dark ? UIColor(white: 1, alpha: 0.33) : UIColor(red: 0, green: 0, blue: 0.05, alpha: 0.227)
        var configuration = UIButton.Configuration.filled()
        configuration.cornerStyle = .fixed
        configuration.background.backgroundInsets.top = -faceRise
        configuration.background.cornerRadius = KeyboardGeometry.cornerRadius
        configuration.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: 2, bottom: 0, trailing: 2)
        configuration.baseBackgroundColor = palette.key
        configuration.baseForegroundColor = palette.text
        configuration.imagePadding = 0
        let keyFontSize = fontSize(for: spec.kind) * appearance.textSize.scale
        configuration.preferredSymbolConfigurationForImage = UIImage.SymbolConfiguration(pointSize: keyFontSize, weight: .regular)
        var title: String?
        switch spec.kind {
        case .text(let value): title = keyTitle(for: value)
        case .shift:
            configuration.image = UIImage(systemName: shiftState == .locked ? "capslock.fill" : shiftState.isUpper ? "shift.fill" : "shift")
            configuration.baseBackgroundColor = shiftState.isUpper ? palette.key : palette.control
            button.accessibilityValue = shiftState == .locked ? "Caps Lock on" : shiftState.isUpper ? "Uppercase" : "Lowercase"
        case .delete:
            configuration.image = UIImage(systemName: "delete.left")
            configuration.baseBackgroundColor = palette.control
        case .modeSwitch(let value):
            title = value
            configuration.baseBackgroundColor = palette.control
        case .space:
            if #available(iOS 26.0, *) { title = "" } else { title = "space" }
        case .return:
            title = KeyboardInputPolicy.returnTitle(textDocumentProxy.returnKeyType ?? .default)
            if title == nil { configuration.image = UIImage(systemName: "return") }
            configuration.baseBackgroundColor = title == nil ? palette.control : .systemBlue
            configuration.baseForegroundColor = title == nil ? palette.text : .white
            button.isEnabled = textDocumentProxy.enablesReturnKeyAutomatically != true || textDocumentProxy.hasText
        case .globe:
            configuration.image = UIImage(systemName: "globe")
            configuration.baseBackgroundColor = palette.control
        }
        configuration.title = title
        let compactSymbolLabel = title == "#+=" && !layoutProfile.isLandscape && appearance.size == .standard
            && traitCollection.userInterfaceIdiom == .phone && Self.systemMajorVersion >= 26
        configuration.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { incoming in
            var outgoing = incoming
            outgoing.font = UIFont.systemFont(ofSize: keyFontSize, weight: compactSymbolLabel ? .semibold : .regular)
            if compactSymbolLabel { outgoing[AttributeScopes.UIKitAttributes.KernAttribute.self] = 1.2 }
            return outgoing
        }
        button.configuration = configuration
        button.layer.cornerCurve = .continuous
        button.titleLabel?.adjustsFontSizeToFitWidth = true
        button.titleLabel?.minimumScaleFactor = 0.75
        button.accessibilityLabel = accessibilityLabel(for: spec.kind)
        button.accessibilityTraits.insert(.keyboardKey)
        button.kind = spec.kind
        if let globe = button as? KeyboardGlobeButton {
            globe.previewActivity = { [weak self, weak globe] pressed in
                guard let globe else { return }
                self?.changeCharacterPreview(owner: globe, candidate: pressed ? globe : nil, released: !pressed)
            }
            button.addTarget(self, action: #selector(handleInputModeList(from:with:)), for: .allTouchEvents)
        } else {
            button.addAction(UIAction { [weak self] _ in self?.handleKey(spec.kind) }, for: .touchUpInside)
        }
        if let key = button as? KeyboardKeyButton {
            key.typingFeedback = { [weak self] in
                guard let self, self.appearance.playsTypingHaptics, !UIAccessibility.isVoiceOverRunning else { return }
                self.playTypingImpact()
            }
            if case .text = spec.kind {
                key.previewText = title
                // The enlarged letter is already the pressed face. Avoid a gray
                // flash before or after its cap on fast taps.
                key.usesFaceTint = { [weak self] in
                    self?.appearance.showsCharacterPreview != true || UIAccessibility.isVoiceOverRunning
                }
            }
            if case .modeSwitch = spec.kind {
                // On a page switch the changed layout is the pressed feedback.
                let changesOnRelease: Bool
                if case .modeSwitch("123") = spec.kind { changesOnRelease = keyboardMode == .alternateSymbols }
                else { changesOnRelease = false }
                key.usesFaceTint = { changesOnRelease }
            }
            if case .delete = spec.kind {
                key.behavior = .delete
                let outline = configuration.image, filled = UIImage(systemName: "delete.left.fill")
                key.pressStateChanged = { [weak key] pressed in
                    UIView.performWithoutAnimation { key?.configuration?.image = pressed ? filled : outline }
                }
                key.deleteWordGroup = { [weak self] in
                    guard let self, !self.showsDictationPanel, !self.isTrackpadActive else { return }
                    let document = self.textDocumentProxy
                    let count = KeyboardDeleteCadence.deletionCount(before: document.documentContextBeforeInput,
                        hasSelection: document.selectedText?.isEmpty == false)
                    self.pendingSpaceTap = nil
                    for _ in 0..<count { document.deleteBackward() }
                    self.synchronizeInputTraits()
                }
            }
            if case .space = spec.kind {
                key.behavior = .space
                key.accessibilityHint = "Touch and hold, then slide to move the cursor."
            }
            key.neighborAtPoint = { [weak self] point, source in
                guard let self else { return nil }
                let position = source.convert(point, to: self.keyboardShell)
                guard self.keyboardShell.bounds.insetBy(dx: -6, dy: -8).contains(position) else { return nil }
                // Use exactly the same physical key surfaces on down, drag and release.
                // A wide space bar's edge can be closer to a letter's center than its own.
                let bounds = self.keyboardShell.bounds
                let inside = CGPoint(x: min(max(position.x, bounds.minX), bounds.maxX - 0.5),
                                     y: min(max(position.y, bounds.minY), bounds.maxY - 0.5))
                return self.keyboardShell.hitTest(inside, with: nil) as? KeyboardKeyButton
            }
            if case .text(let raw) = spec.kind, !KeyboardAlternates.values(for: raw).isEmpty {
                key.beginAlternates = { [weak self, weak key] in
                    guard let self, let key, self.alternateOwner == nil, !self.showsDictationPanel,
                          !self.isTrackpadActive, !UIAccessibility.isVoiceOverRunning,
                          let text = key.previewText else { return false }
                    self.clearCharacterPreview()
                    self.alternateOwner = key
                    self.alternateStrip.tintColor = self.palette.text
                    self.alternateStrip.present(KeyboardAlternates.values(for: text),
                        key: key.convert(key.bounds, to: self.view), in: self.view.bounds,
                        palette: self.palette, scale: self.appearance.textSize.scale)
                    self.view.bringSubviewToFront(self.alternateStrip)
                    return true
                }
                key.selectAlternate = { [weak self, weak key] point in
                    guard let self, let key, self.alternateOwner === key else { return nil }
                    return self.alternateStrip.select(at: key.convert(point, to: self.view))
                }
                key.endAlternates = { [weak self, weak key] in
                    guard let self, self.alternateOwner === key else { return }
                    self.alternateOwner = nil; self.alternateStrip.dismiss()
                }
                key.accessibilityCustomActions = KeyboardAlternates.values(for: raw).dropFirst().map { value in
                    UIAccessibilityCustomAction(name: value) { [weak self] _ in
                        guard let self, !self.showsDictationPanel, !self.isTrackpadActive else { return false }
                        self.handleKey(.text(value)); return true
                    }
                }
            }
            let owner = ObjectIdentifier(key)
            var uppercaseAtDown = false
            // Space and Return participate in the same two-thumb sequence as letters.
            let ordersLetters: Bool
            switch spec.kind { case .text, .space, .return: ordersLetters = true; default: ordersLetters = false }
            if ordersLetters {
                key.resolveLetter = { [weak self] chosen, alternate in
                    let uppercase = uppercaseAtDown
                    self?.letterOrder.end(owner, action: chosen.map { target in
                        { [weak self] in
                            if case .text(let value) = target.kind, uppercase || alternate != nil {
                                self?.handleKey(.text(alternate ?? value), uppercase: uppercase)
                            } else { target.sendActions(for: .touchUpInside) }
                        }
                    })
                }
            }
            key.touchActivity = { [weak self, weak key] began in
                guard let self, let key else { return }
                self.activeKeyTouches = max(0, self.activeKeyTouches + (began ? 1 : -1))
                if began {
                    if ordersLetters { self.letterOrder.begin(owner) }
                    if case .text = spec.kind {
                        uppercaseAtDown = self.heldShift != nil
                        if uppercaseAtDown { self.usedShift = true }
                        if self.heldPageKey != nil { self.usedPageChord = true }
                    }
                    if case .shift = spec.kind {
                        self.heldShift = key; self.usedShift = false; self.refreshKeyFaces()
                    }
                    if case .modeSwitch(let title) = spec.kind { self.showHeldPage(from: key, title: title) }
                } else {
                    self.finishPageIfPossible()
                    self.synchronizeInputTraits()
                }
            }
            if case .shift = spec.kind {
                key.finishModifier = { [weak self, weak key] chosen in
                    guard let self, let key, self.heldShift === key else { return false }
                    let used = self.usedShift
                    self.heldShift = nil; self.usedShift = false
                    if chosen === key, !used { self.handleKey(.shift) }
                    else if case .text(let value) = chosen?.kind { self.handleKey(.text(value), uppercase: true) }
                    self.refreshKeyFaces()
                    return true
                }
            }
            if case .modeSwitch = spec.kind {
                key.finishModifier = { [weak self, weak key] chosen in
                    guard let self, let key, self.heldPageKey === key, let origin = self.sourcePage else { return false }
                    if case .text(let value) = chosen?.kind { self.handleKey(.text(value)) }
                    let latched = chosen != nil && chosen === key.feedbackMirror && !self.usedPageChord
                    self.pageAfterRelease = latched ? self.keyboardMode : origin
                    return true
                }
            }
            key.moveCursor = { [weak self] offset in
                self?.pendingSpaceTap = nil
                self?.manualShift = false
                self?.textDocumentProxy.adjustTextPosition(byCharacterOffset: offset)
            }
            key.previewChanged = { [weak self, weak key] candidate, released in
                guard let key else { return }
                self?.changeCharacterPreview(owner: key, candidate: candidate, released: released)
            }
            key.trackpadActivity = { [weak self] active in
                guard let self else { return }
                self.isTrackpadActive = active
                self.keyButtons.forEach { $0.showTrackpad(active) }
            }
            keyButtons.append(key)
        }
        return button
    }

    private func cancelTypingGestures() {
        guard !resettingTouches else { return }
        resettingTouches = true
        letterOrder.reset()
        (keyButtons + previousPageButtons).forEach { $0.cancelTrackingTouch() }
        heldShift = nil; usedShift = false
        if pageOverlay != nil { pageAfterRelease = sourcePage ?? .letters; finishPageIfPossible() }
        alternateOwner = nil; alternateStrip.dismiss()
        clearCharacterPreview()
        resettingTouches = false
    }

    private func clearCharacterPreview() {
        previewTouches.removeAll()
        previewGeneration += 1
        previewDismissal?.cancel()
        previewDismissal = nil
        keyPreview.layer.removeAllAnimations()
        keyPreview.isHidden = true
        keyPreview.alpha = 1
    }

    private func changeCharacterPreview(owner: KeyboardFeedbackButton, candidate: KeyboardFeedbackButton?, released: Bool) {
        let id = ObjectIdentifier(owner)
        let previous = previewTouches.last?.owner
        previewTouches.removeAll { $0.owner == id }
        if let candidate, candidate.previewText != nil || (appearance.showsControlPreview && candidate.kind != nil) {
            previewTouches.append((id, candidate))
        } else if previous != id {
            // A fresh control press dismisses any released letter's brief hold.
            if candidate != nil && previewTouches.isEmpty && !keyPreview.isHidden { clearCharacterPreview() }
            return
        }

        previewGeneration += 1
        let generation = previewGeneration
        previewDismissal?.cancel()
        previewDismissal = nil
        keyPreview.layer.removeAllAnimations()
        keyPreview.alpha = 1
        guard appearance.showsCharacterPreview, alternateOwner == nil, !isTrackpadActive, !showsDictationPanel, !UIAccessibility.isVoiceOverRunning else {
            clearCharacterPreview()
            return
        }
        guard let key = previewTouches.last?.key else {
            guard released, !UIAccessibility.isReduceMotionEnabled else {
                keyPreview.isHidden = true
                return
            }
            // In the system reference the cap stays fully opaque, then clears in
            // a single frame. This short visual hold never delays the document.
            let item = DispatchWorkItem { [weak self] in
                guard let self, self.previewGeneration == generation else { return }
                self.keyPreview.isHidden = true
                self.previewDismissal = nil
            }
            previewDismissal = item
            DispatchQueue.main.asyncAfter(deadline: .now() + KeyboardCharacterPreview.releaseHold, execute: item)
            return
        }
        let frame = key.convert(key.bounds, to: view)
        let edge = keyboardShell.frame.minX + containerStack.frame.minX
        guard let text = key.previewText else {
            let label: String, symbol: String?
            switch key.kind {
            case .space: (label, symbol) = ("␣", "space")
            case .delete: (label, symbol) = ("⌫", "delete.left")
            case .return:
                let title = KeyboardInputPolicy.returnTitle(textDocumentProxy.returnKeyType ?? .default)
                (label, symbol) = (title ?? "↵", title == nil ? "return" : nil)
            case .shift: (label, symbol) = ("⇧", displayShiftState == .locked ? "capslock.fill" : "shift.fill")
            case .modeSwitch(let page): (label, symbol) = (page, nil)
            case .globe: (label, symbol) = ("◎", "globe")
            default: keyPreview.isHidden = true; return
            }
            let fontSize = (layoutProfile.isLandscape ? 18.0 : 22.0) * appearance.textSize.scale
            let h = min(44, frame.height + 3)
            let w = min(view.bounds.width-2*edge, max(44, ceil((label as NSString).size(withAttributes:
                [.font: UIFont.systemFont(ofSize: fontSize, weight: .medium)]).width) + 16))
            guard w > 0, h > 0 else { keyPreview.isHidden = true; return }
            keyPreview.frame = CGRect(x: min(max(frame.midX-w/2, edge), view.bounds.width-edge-w),
                                      y: max(0, frame.minY-key.faceRise-h-3), width: w, height: h)
            keyPreview.configureControl(title: label, symbol: symbol, fill: palette.key, ink: palette.text, fontSize: fontSize)
            keyPreview.layer.shadowOpacity = 0.22
            keyPreview.isHidden = false
            view.bringSubviewToFront(keyPreview)
            return
        }
        keyPreview.layer.shadowOpacity = 0
        let width = min(view.bounds.width - 2 * edge, frame.width + (layoutProfile.isLandscape ? 16 : 24))
        guard width >= frame.width, frame.height > 0 else { keyPreview.isHidden = true; return }
        let top = max(view.bounds.minY, frame.minY - (frame.height * 1.5).rounded())
        keyPreview.frame = CGRect(x: min(max(frame.midX - width / 2, edge), view.bounds.width - width - edge),
                                  y: top, width: width, height: frame.maxY - top)
        keyPreview.configure(text: text, key: key.convert(key.bounds, to: keyPreview),
                             fill: palette.key, ink: palette.text,
                             fontSize: (layoutProfile.isLandscape ? 29 : 36) * appearance.textSize.scale)
        keyPreview.isHidden = false
        view.bringSubviewToFront(keyPreview)
    }

    private func fontSize(for kind: KeyKind) -> CGFloat {
        let standardPortrait = Self.systemMajorVersion >= 26 && traitCollection.userInterfaceIdiom == .phone
            && !layoutProfile.isLandscape && appearance.size == .standard
        switch kind {
        case .text:
            return layoutProfile.isLandscape ? 20 : (keyboardMode == .letters ? 23 : 22)
        case .space:
            return 16
        case .modeSwitch(let title):
            if standardPortrait && title == "#+=" { return 11 }
            if standardPortrait && title == "123" && keyboardMode == .alternateSymbols { return 15.5 }
            return standardPortrait ? 18 : 17
        case .return:
            return standardPortrait && KeyboardInputPolicy.returnTitle(textDocumentProxy.returnKeyType ?? .default) == nil ? 15 : 16
        case .shift, .delete:
            return standardPortrait ? 15 : (layoutProfile.isLandscape ? 16 : 18)
        case .globe:
            return layoutProfile.isLandscape ? 16 : 18
        }
    }

    private var smartQuotesInField: Bool {
        KeyboardInputPolicy.smartQuotesAllowed(textDocumentProxy.smartQuotesType ?? .default,
                                               type: inputType, enabled: appearance.usesSmartQuotes)
    }

    private func keyTitle(for value: String) -> String {
        if keyboardMode != .letters, (value == "'" || value == "\""), smartQuotesInField {
            return value == "'" ? "′" : "″"
        }
        guard keyboardMode == .letters else { return value }
        return displayShiftState.isUpper ? value.uppercased() : value
    }

    private func accessibilityLabel(for kind: KeyKind) -> String {
        switch kind {
        case .text(let value):
            return accessibilityLabel(forTextKey: value)
        case .shift:
            return "Shift"
        case .delete:
            return "Delete"
        case .modeSwitch(let title):
            switch title {
            case "ABC": return "Letters"
            case "#+=": return "More symbols"
            default: return "Numbers"
            }
        case .space:
            return "Space"
        case .return:
            return KeyboardInputPolicy.returnTitle(textDocumentProxy.returnKeyType ?? .default)?.capitalized ?? "Return"
        case .globe:
            return "Next keyboard"
        }
    }

    private func accessibilityLabel(forTextKey value: String) -> String {
        switch value {
        case "-": "Hyphen"
        case "/": "Slash"
        case ":": "Colon"
        case ";": "Semicolon"
        case "(": "Left parenthesis"
        case ")": "Right parenthesis"
        case "$": "Dollar sign"
        case "&": "Ampersand"
        case "@": "At sign"
        case "\"": "Quotation mark"
        case ".": "Period"
        case ",": "Comma"
        case "?": "Question mark"
        case "!": "Exclamation mark"
        case "'": "Apostrophe"
        case "[": "Left bracket"
        case "]": "Right bracket"
        case "{": "Left brace"
        case "}": "Right brace"
        case "#": "Number sign"
        case "%": "Percent sign"
        case "^": "Caret"
        case "*": "Asterisk"
        case "+": "Plus sign"
        case "=": "Equals sign"
        case "_": "Underscore"
        case "\\": "Backslash"
        case "|": "Vertical bar"
        case "~": "Tilde"
        case "<": "Less than"
        case ">": "Greater than"
        case "€": "Euro sign"
        case "£": "Pound sign"
        case "¥": "Yen sign"
        case "•": "Bullet"
        default: value
        }
    }

    private func handleKey(_ kind: KeyKind, uppercase: Bool = false) {
        guard !showsDictationPanel else { return }
        dismissGuidance()
        guard !isTrackpadActive else { return }
        if case .shift = kind {} else { lastShiftTap = nil; manualShift = false }
        defer { synchronizeInputTraits() }
        switch kind {
        case .text(let value):
            pendingSpaceTap = nil
            var output = keyboardMode == .letters && (uppercase || displayShiftState.isUpper) ? value.uppercased() : value
            let isApostrophe = value == "'"
            if (isApostrophe || value == "\""), smartQuotesInField {
                let context = textDocumentProxy.documentContextBeforeInput
                output = KeyboardInputPolicy.quotation(value, previous: context?.last,
                    hasContext: context != nil || !textDocumentProxy.hasText)
            }
            textDocumentProxy.insertText(output)
            if isApostrophe, keyboardMode != .letters, !KeyboardInputPolicy.startsWithNumbers(inputType) {
                keyboardMode = .letters
            }
            if keyboardMode == .letters, shiftState == .upper {
                shiftState = .lower
                rebuildKeyboardRowsIfNeeded()
            }
        case .shift:
            pendingSpaceTap = nil
            let now = Date.timeIntervalSinceReferenceDate
            let wasLocked = shiftState == .locked
            shiftState = shiftState.tapped(at: now, after: lastShiftTap)
            lastShiftTap = wasLocked ? nil : now
            manualShift = true
            rebuildKeyboardRowsIfNeeded()
        case .delete:
            pendingSpaceTap = nil
            textDocumentProxy.deleteBackward()
        case .modeSwitch(let title):
            pendingSpaceTap = nil
            switch title {
            case "ABC": keyboardMode = .letters
            case "#+=": keyboardMode = .alternateSymbols
            default: keyboardMode = .symbols
            }
            shiftState = .lower
            rebuildKeyboardRowsIfNeeded()
        case .space:
            insertSpace()
            if !KeyboardInputPolicy.startsWithNumbers(inputType) { keyboardMode = .letters }
        case .return:
            pendingSpaceTap = nil
            textDocumentProxy.insertText("\n")
        case .globe:
            pendingSpaceTap = nil
            break
        }
    }

    private func insertSpace() {
        let now = Date()
        let contextBeforeInput = textDocumentProxy.documentContextBeforeInput
        let contextAfterInput = textDocumentProxy.documentContextAfterInput ?? ""
        let selectedText = textDocumentProxy.selectedText
        if KeyboardDoubleSpacePeriodPolicy.shouldInsertPeriod(
            after: pendingSpaceTap,
            contextBeforeInput: contextBeforeInput,
            contextAfterInput: contextAfterInput,
            selectedText: selectedText,
            now: now
        ) {
            pendingSpaceTap = nil
            textDocumentProxy.deleteBackward()
            textDocumentProxy.insertText(". ")
            return
        }

        textDocumentProxy.insertText(" ")
        guard selectedText?.isEmpty != false,
              let contextBeforeInput
        else {
            pendingSpaceTap = nil
            return
        }

        pendingSpaceTap = KeyboardSpaceTap(
            occurredAt: now,
            expectedContextBeforeInput: contextBeforeInput + " ",
            expectedContextAfterInput: contextAfterInput
        )
    }

    private var usableShortcuts: [KeyboardShortcutPayload] {
        Array(
            (payload?.shortcuts.compactMap { shortcut -> KeyboardShortcutPayload? in
                guard normalized(shortcut.body) != nil else { return nil }
                return shortcut
            } ?? []).prefix(4)
        )
    }

    private func effectiveSession(_ session: KeyboardSessionPayload) -> KeyboardSessionPayload {
        session.collapsedIfStale()
    }

    @discardableResult
    private func markSessionInserted(_ session: KeyboardSessionPayload) -> Bool {
        do {
            guard let newPayload = try KeyboardSharedStore.claimInsertion(for: session) else {
                reloadPayload()
                return false
            }
            payload = newPayload
            renderPayload()
            return true
        } catch {
            recordDiagnostic(.commandWriteFailed, detail: "inserted")
            return false
        }
    }

    private func consumeAutomaticInsertionIfNeeded(_ session: KeyboardSessionPayload) {
        guard viewIfLoaded?.window != nil,
              KeyboardSessionContinuity.shouldAutomaticallyInsert(session),
              let sessionID = normalized(session.sessionID),
              !consumedAutomaticInsertionSessionIDs.contains(sessionID),
              let text = normalized(session.resultText)
        else {
            return
        }

        guard markSessionInserted(session) else { return }
        consumedAutomaticInsertionSessionIDs.insert(sessionID)

        impact()
        textDocumentProxy.insertText(KeyboardSessionContinuity.automaticInsertionText(
            text,
            contextBeforeInput: textDocumentProxy.documentContextBeforeInput,
            selectedText: textDocumentProxy.selectedText
        ))
        recordDiagnostic(.insertTapped, detail: "automatic")
        UIAccessibility.post(notification: .announcement, argument: "Dictation inserted.")
    }

    private func normalized(_ value: String?) -> String? {
        guard let value else { return nil }
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

    private func updateColors() {
        let appearanceStyle = colorStyle
        guard lastColorStyle != appearanceStyle else { return }
        lastColorStyle = appearanceStyle
        view.backgroundColor = palette.background
        keyboardShell.backgroundColor = .clear
        UIView.performWithoutAnimation {
            style(vyrraButton, emphasized: true)
            style(menuButton, emphasized: false)
            dictationPanel.apply(palette)
        }
        guidanceBubble.backgroundColor = palette.primary
        guidanceLabel.textColor = palette.primaryText
    }

    private func style(_ button: UIButton, emphasized: Bool) {
        button.configuration?.baseBackgroundColor = emphasized ? palette.primary : palette.control
        button.configuration?.baseForegroundColor = emphasized ? palette.primaryText : palette.text
        button.tintColor = emphasized ? palette.primaryText : palette.text
        button.alpha = 1
        button.semanticContentAttribute = .forceLeftToRight
        button.imageView?.contentMode = .scaleAspectFit
        button.layer.shadowColor = UIColor.black.cgColor
        button.layer.shadowOpacity = emphasized ? 0.14 : 0.04
        button.layer.shadowRadius = emphasized ? 8 : 4
        button.layer.shadowOffset = CGSize(width: 0, height: emphasized ? 3 : 1)
    }

    /// Wakes the Taptic Engine on touch-down so the tap's impact isn't late.
    private func prepareImpact() {
        guard appearance.hapticsEnabled != false else { return }
        impactGenerator.prepare()
    }

    private func impact() {
        guard appearance.hapticsEnabled != false else { return }
        impactGenerator.impactOccurred()
        impactGenerator.prepare()
    }

    private func recordDiagnostic(_ type: KeyboardDiagnosticEventType, detail: String) {
        try? KeyboardSharedStore.appendDiagnostic(
            KeyboardDiagnosticEntry(type: type, detail: detail)
        )
    }

    private var colorStyle: UIUserInterfaceStyle {
        switch textDocumentProxy.keyboardAppearance {
        case .dark: .dark
        case .light: .light
        default: traitCollection.userInterfaceStyle
        }
    }
    private var palette: KeyboardPalette { KeyboardPalette(style: colorStyle) }
}
