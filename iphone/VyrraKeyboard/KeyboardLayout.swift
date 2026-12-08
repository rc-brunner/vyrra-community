import UIKit

final class KeyboardInputView: UIInputView, UIInputViewAudioFeedback {
    var enableInputClicksWhenVisible: Bool { true }
    weak var typingRegion: UIView?

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        let original = super.hitTest(point, with: event)
        guard original === self || original == nil, bounds.contains(point),
              let region = typingRegion, region.superview?.isUserInteractionEnabled == true else { return original }
        let local = region.convert(point, from: self)
        guard local.y >= 0, local.y < region.bounds.height, region.bounds.width > 1,
              local.x >= -8, local.x < region.bounds.width+8 else { return original }
        let inside = CGPoint(x: min(max(local.x, 0), region.bounds.width-0.5), y: local.y)
        return region.hitTest(inside, with: event) ?? original
    }
}
#if KEYBOARD_TESTING
@testable import Vyrra
#endif

enum KeyboardMode {
    case letters
    case symbols
    case alternateSymbols
}

enum KeyKind {
    case text(String)
    case shift
    case delete
    case modeSwitch(String)
    case space
    case `return`
    case globe
}

struct KeySpec {
    let kind: KeyKind
    let width: CGFloat

    static func text(_ value: String, width: CGFloat = 1) -> KeySpec {
        KeySpec(kind: .text(value), width: width)
    }
}

struct KeyboardRowSpec {
    let keys: [KeySpec]
    let referenceUnitCount: CGFloat?
    let height: CGFloat
    let letterControls: Bool

    init(
        keys: [KeySpec],
        referenceUnitCount: CGFloat? = nil,
        height: CGFloat = KeyboardGeometry.keyHeight,
        letterControls: Bool = false
    ) {
        self.keys = keys
        self.referenceUnitCount = referenceUnitCount
        self.height = height
        self.letterControls = letterControls
    }
}

final class KeyboardKeyRowView: UIView {
    private let weightedButtons: [(button: UIButton, weight: CGFloat)]
    private let referenceUnitCount: CGFloat?
    private let rowHeight: CGFloat
    private let letterControls: Bool
    private let symbolControls: Bool
    private let actionCells: Bool

    init(buttons: [(UIButton, CGFloat)], referenceUnitCount: CGFloat?, height: CGFloat, letterControls: Bool, actionCells: Bool = false, symbolControls: Bool = false) {
        weightedButtons = buttons.map { (button: $0.0, weight: $0.1) }
        self.referenceUnitCount = referenceUnitCount
        rowHeight = height
        self.letterControls = letterControls
        self.actionCells = actionCells
        self.symbolControls = symbolControls
        super.init(frame: .zero)

        weightedButtons.forEach { addSubview($0.button) }
        heightAnchor.constraint(equalToConstant: rowHeight).isActive = true
        setContentHuggingPriority(.required, for: .vertical)
        setContentCompressionResistancePriority(.required, for: .vertical)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override var intrinsicContentSize: CGSize {
        CGSize(width: UIView.noIntrinsicMetric, height: rowHeight)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let frames = symbolControls ? KeyboardGeometry.symbolControlFrames(in: bounds) : actionCells ? KeyboardGeometry.actionRowFrames(cells: weightedButtons.map { $0.weight }, in: bounds) : letterControls ? KeyboardGeometry.letterControlFrames(in: bounds) : KeyboardGeometry.frames(
            for: weightedButtons.map { $0.weight },
            in: bounds,
            referenceUnitCount: referenceUnitCount
        )

        zip(weightedButtons, frames).forEach { weightedButton, frame in
            weightedButton.button.frame = frame
        }
    }

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        if let directHit = super.hitTest(point, with: event), directHit !== self {
            return directHit
        }

        guard bounds.contains(point) else { return nil }
        return weightedButtons
            .filter { !$0.button.isHidden && $0.button.isUserInteractionEnabled && $0.button.isEnabled }
            .min { lhs, rhs in
                func distance(_ frame: CGRect) -> CGFloat { max(frame.minX - point.x, point.x - frame.maxX, 0) }
                return distance(lhs.button.frame) < distance(rhs.button.frame)
            }?
            .button
    }
}

/// Highlight the whole face immediately without moving a key or changing its
/// hit target. A second finger can independently own the same selected face.
class KeyboardFeedbackButton: UIButton {
    var kind: KeyKind?
    var previewText: String?
    var usesFaceTint: (() -> Bool)?
    var pressStateChanged: ((Bool) -> Void)?
    var faceRise: CGFloat = 0
    var pressedInk: UIColor = .clear { didSet { pressLayer.backgroundColor = pressedInk.cgColor } }
    private let pressLayer = CALayer()
    private var pressOwners = Set<ObjectIdentifier>()
    var showsPress: Bool { !pressOwners.isEmpty }
    override init(frame: CGRect) {
        super.init(frame: frame)
        pressLayer.opacity = 0
        pressLayer.zPosition = 1
        pressLayer.cornerRadius = KeyboardGeometry.cornerRadius
        pressLayer.cornerCurve = .continuous
        layer.addSublayer(pressLayer)
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }
    override func layoutSubviews() {
        super.layoutSubviews()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        pressLayer.frame = CGRect(x: 0, y: -faceRise, width: bounds.width, height: bounds.height + faceRise)
        CATransaction.commit()
    }
    func press(_ owner: ObjectIdentifier, active: Bool, released: Bool = false) {
        let wasPressed = showsPress
        if active && isEnabled { pressOwners.insert(owner) } else { pressOwners.remove(owner) }
        guard showsPress != wasPressed else { return }
        pressStateChanged?(showsPress)
        pressLayer.removeAnimation(forKey: "release")
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let tint = usesFaceTint?() ?? true
        pressLayer.opacity = showsPress && tint ? 1 : 0
        CATransaction.commit()
        if tint, !showsPress, released, !UIAccessibility.isReduceMotionEnabled {
            let fade = CABasicAnimation(keyPath: "opacity")
            fade.fromValue = 1; fade.toValue = 0; fade.duration = KeyboardCharacterPreview.releaseHold
            fade.timingFunction = CAMediaTimingFunction(name: .easeOut)
            pressLayer.add(fade, forKey: "release")
        }
    }
}

/// Keep UIKit's press-and-hold input-mode picker on the globe.
final class KeyboardGlobeButton: KeyboardFeedbackButton {
    var previewActivity: ((Bool) -> Void)?
    override var isHighlighted: Bool {
        didSet {
            guard oldValue != isHighlighted else { return }
            press(ObjectIdentifier(self), active: isHighlighted, released: !isHighlighted)
            previewActivity?(isHighlighted)
        }
    }
}

/// Keep touch ownership on the original key while letting the finger choose a
/// neighbor on release. Accessibility activation still uses the normal action.
final class KeyboardKeyButton: KeyboardFeedbackButton {
    enum Behavior { case regular, delete, space }
    var behavior: Behavior = .regular
    var deleteWordGroup: (() -> Void)?
    private var didDelete = false
    var neighborAtPoint: ((CGPoint, UIView) -> KeyboardKeyButton?)?
    var touchActivity: ((Bool) -> Void)?
    var typingFeedback: (() -> Void)?
    var resolveLetter: ((KeyboardKeyButton?, String?) -> Void)?
    var finishModifier: ((KeyboardKeyButton?) -> Bool)?
    var beginAlternates: (() -> Bool)?
    var selectAlternate: ((CGPoint) -> String?)?
    var endAlternates: (() -> Void)?
    private var showingAlternates = false
    var moveCursor: ((Int) -> Void)?
    var previewChanged: ((KeyboardKeyButton?, Bool) -> Void)?
    var trackpadActivity: ((Bool) -> Void)?
    private var configurationBeforeTrackpad: UIButton.Configuration?
    weak var feedbackMirror: KeyboardKeyButton?
    private weak var candidate: KeyboardKeyButton?
    private var holdTimer: Timer?
    private var repeatTimer: Timer?
    private var startPoint = CGPoint.zero
    private var cursorMovement: KeyboardCursorMovement?
    private var trackingFinger = false

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard isEnabled, let touch = touches.first else { return }
        trackingFinger = true
        touchActivity?(true)
        startPoint = touch.location(in: self)
        setCandidate(self)
        UIDevice.current.playInputClick()
        typingFeedback?()
        if behavior == .delete {
            didDelete = false
            let timer = Timer(fire: Date(timeIntervalSinceNow: KeyboardDeleteCadence.firstEdit), interval: 0, repeats: false) { [weak self] _ in
                guard let self, self.trackingFinger, self.candidate === self else { return }
                self.performFirstDelete()
                self.startDeleteRepeat()
            }
            holdTimer = timer
            RunLoop.main.add(timer, forMode: .common)
            return
        }
        guard behavior != .regular || beginAlternates != nil else { return }
        holdTimer = Timer.scheduledTimer(withTimeInterval: 0.4, repeats: false) { [weak self] _ in
            guard let self, self.trackingFinger else { return }
            if self.behavior == .regular {
                guard self.candidate === self else { return }
                self.showingAlternates = self.beginAlternates?() == true
            } else {
                self.cursorMovement = KeyboardCursorMovement(origin: self.startPoint.x)
                self.setCandidate(nil)
                self.trackpadActivity?(true)
            }
        }
        if let timer = holdTimer { RunLoop.main.add(timer, forMode: .common) }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard trackingFinger, let touch = touches.first else { return }
        let point = touch.location(in: self)
        if showingAlternates { _ = selectAlternate?(point); return }
        if behavior == .regular, hypot(point.x - startPoint.x, point.y - startPoint.y) > 9 {
            holdTimer?.invalidate()
        }
        if behavior == .space, cursorMovement != nil {
            let offset = cursorMovement?.offset(at: point.x) ?? 0
            if offset != 0 { moveCursor?(offset) }
            return
        }
        if behavior == .delete {
            if !bounds.insetBy(dx: -20, dy: -20).contains(point) {
                holdTimer?.invalidate(); repeatTimer?.invalidate(); setCandidate(nil)
            }
            return
        }
        if behavior == .space, abs(point.x - startPoint.x) + abs(point.y - startPoint.y) > 12 {
            holdTimer?.invalidate()
        }
        setCandidate(neighborAtPoint?(point, self))
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard trackingFinger else { return }
        let point = touches.first?.location(in: self)
        if behavior == .delete, !didDelete, candidate === self, let point,
           bounds.insetBy(dx: -20, dy: -20).contains(point) { performFirstDelete() }
        let alternate = showingAlternates ? point.flatMap { selectAlternate?($0) } : nil
        if !showingAlternates, behavior != .delete, cursorMovement == nil, let point {
            setCandidate(neighborAtPoint?(point, self))
        }
        // A stationary press still owns the 123 key after its visible mirror changes
        // to ABC. Resolve through the mirror without flashing ABC in the preview.
        let target = candidate === self ? (feedbackMirror ?? candidate) : candidate
        let chosen = showingAlternates ? (alternate == nil ? nil : self) : target
        let shouldInsert = behavior != .delete && cursorMovement == nil
        finishTracking(released: chosen != nil && cursorMovement == nil && !showingAlternates)
        if finishModifier?(shouldInsert ? chosen : nil) != true {
            if let resolveLetter { resolveLetter(shouldInsert ? chosen : nil, alternate) }
            else if shouldInsert { chosen?.sendActions(for: .touchUpInside) }
        }
        touchActivity?(false)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard trackingFinger else { return }
        finishTracking()
        _ = finishModifier?(nil)
        resolveLetter?(nil, nil)
        touchActivity?(false)
    }

    private func performFirstDelete() {
        guard !didDelete else { return }
        didDelete = true
        sendActions(for: .touchUpInside)
    }

    private func startDeleteRepeat() {
        var repeats = 0
        let timer = Timer(fire: Date(timeIntervalSinceNow: KeyboardDeleteCadence.firstRepeat),
                          interval: KeyboardDeleteCadence.characterInterval, repeats: true) { [weak self] timer in
            guard let self, self.trackingFinger, self.candidate === self else { timer.invalidate(); return }
            if repeats == KeyboardDeleteCadence.characterRepeats {
                timer.invalidate()
                self.deleteWordGroup?()
                let words = Timer(fire: Date(timeIntervalSinceNow: KeyboardDeleteCadence.wordInterval),
                                  interval: KeyboardDeleteCadence.wordInterval, repeats: true) { [weak self] timer in
                    guard let self, self.trackingFinger, self.candidate === self else { timer.invalidate(); return }
                    self.deleteWordGroup?()
                    UIDevice.current.playInputClick()
                }
                self.repeatTimer = words
                RunLoop.main.add(words, forMode: .common)
            } else {
                repeats += 1
                self.sendActions(for: .touchUpInside)
            }
            UIDevice.current.playInputClick()
        }
        repeatTimer = timer
        RunLoop.main.add(timer, forMode: .common)
    }

    override func accessibilityActivate() -> Bool {
        guard isEnabled else { return false }
        UIDevice.current.playInputClick()
        typingFeedback?()
        sendActions(for: .touchUpInside)
        return true
    }

    func showTrackpad(_ active: Bool) {
        if active {
            guard configurationBeforeTrackpad == nil else { return }
            configurationBeforeTrackpad = configuration
            configuration?.title = ""
            configuration?.image = nil
        } else if let saved = configurationBeforeTrackpad {
            configuration = saved
            configurationBeforeTrackpad = nil
        }
    }

    func cancelTrackingTouch() {
        guard trackingFinger else { return }
        finishTracking()
        _ = finishModifier?(nil)
        resolveLetter?(nil, nil)
        touchActivity?(false)
    }

    private func setCandidate(_ key: KeyboardKeyButton?, released: Bool = false) {
        let next = key != nil && key === feedbackMirror ? self : key
        guard candidate !== next else { return }
        let owner = ObjectIdentifier(self)
        candidate?.press(owner, active: false, released: released)
        candidate?.feedbackMirror?.press(owner, active: false, released: released)
        candidate = next
        next?.press(owner, active: true)
        next?.feedbackMirror?.press(owner, active: true)
        previewChanged?(next, released)
    }

    private func finishTracking(released: Bool = false) {
        trackingFinger = false
        holdTimer?.invalidate(); holdTimer = nil
        repeatTimer?.invalidate(); repeatTimer = nil
        if showingAlternates { endAlternates?(); showingAlternates = false }
        if cursorMovement != nil { trackpadActivity?(false) }
        cursorMovement = nil
        setCandidate(nil, released: released)
    }

    deinit { holdTimer?.invalidate(); repeatTimer?.invalidate() }
}


/// Rows have visual spacing, but the typing surface must not have dead strips.
final class KeyboardTouchRegion: UIView {
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        guard isUserInteractionEnabled, !isHidden, bounds.contains(point) else { return nil }
        let hit = super.hitTest(point, with: event)
        if hit is UIControl { return hit }
        func controls(in view: UIView) -> [UIControl] {
            view.subviews.flatMap { child -> [UIControl] in
                if let control = child as? UIControl {
                    return control.isEnabled && !control.isHidden ? [control] : []
                }
                return controls(in: child)
            }
        }
        return controls(in: self).min { lhs, rhs in
            func distance(_ control: UIControl) -> CGFloat {
                var face = control.bounds
                let rise = (control as? KeyboardFeedbackButton)?.faceRise ?? 0
                face.origin.y -= rise
                face.size.height += rise
                let frame = control.convert(face, to: self)
                let dx = max(frame.minX - point.x, 0, point.x - frame.maxX)
                let dy = max(frame.minY - point.y, 0, point.y - frame.maxY)
                return hypot(dx, dy)
            }
            return distance(lhs) < distance(rhs)
        } ?? hit
    }
}


/// Two-thumb taps can end in the opposite order to their beginnings. Only
/// overlapping character touches wait for an earlier finger to settle.
final class KeyboardLetterOrder {
    private struct Touch {
        let owner: ObjectIdentifier
        var resolved = false
        var action: (() -> Void)?
    }
    private var touches: [Touch] = []

    func begin(_ owner: ObjectIdentifier) { touches.append(Touch(owner: owner)) }

    func end(_ owner: ObjectIdentifier, action: (() -> Void)?) {
        guard let index = touches.firstIndex(where: { $0.owner == owner && !$0.resolved }) else { return }
        touches[index].resolved = true
        touches[index].action = action
        while touches.first?.resolved == true { touches.removeFirst().action?() }
    }

    func reset() { touches.removeAll() }
}

/// Draw a single opaque key from its enlarged head down to the original face.
final class KeyboardCharacterPreview: UILabel {
    static let releaseHold: TimeInterval = 0.040
    private var cap = UIBezierPath()
    private var fill = UIColor.clear
    private var glyphRect = CGRect.zero
    private var controlImage: UIImage?

    func configureControl(title: String, symbol: String?, fill: UIColor, ink: UIColor, fontSize: CGFloat) {
        self.fill = fill
        font = .systemFont(ofSize: fontSize, weight: .medium)
        textColor = ink
        text = title
        controlImage = symbol.flatMap { UIImage(systemName: $0, withConfiguration:
            UIImage.SymbolConfiguration(pointSize: fontSize, weight: .medium)) }?.withTintColor(ink, renderingMode: .alwaysOriginal)
        cap = UIBezierPath(roundedRect: bounds, cornerRadius: 10)
        if let size = controlImage?.size {
            let ratio = min(1, (bounds.width - 10) / size.width, (bounds.height - 8) / size.height)
            let w = size.width * ratio, h = size.height * ratio
            glyphRect = CGRect(x: (bounds.width-w)/2, y: (bounds.height-h)/2, width: w, height: h)
        } else {
            glyphRect = CGRect(x: 0, y: (bounds.height-font.lineHeight)/2, width: bounds.width, height: ceil(font.lineHeight))
        }
        setNeedsDisplay()
    }

    func configure(text: String, key: CGRect, fill: UIColor, ink: UIColor, fontSize: CGFloat) {
        controlImage = nil
        self.text = text
        self.fill = fill
        textColor = ink
        font = .systemFont(ofSize: fontSize)
        let w = bounds.width, h = bounds.height
        let left = max(0, key.minX), right = min(w, key.maxX), rise = max(0, key.minY)
        let r = min(11, w / 5)
        let baseR = min(KeyboardGeometry.cornerRadius, key.width / 3)
        let shoulder = min(18, rise * 0.32)
        let path = UIBezierPath()
        path.move(to: CGPoint(x: r, y: 0))
        path.addLine(to: CGPoint(x: w-r, y: 0))
        path.addQuadCurve(to: CGPoint(x: w, y: r), controlPoint: CGPoint(x: w, y: 0))
        path.addLine(to: CGPoint(x: w, y: rise-shoulder))
        path.addCurve(to: CGPoint(x: right, y: rise+4), controlPoint1: CGPoint(x: w, y: rise-6),
                      controlPoint2: CGPoint(x: right, y: rise-7))
        path.addLine(to: CGPoint(x: right, y: h-baseR))
        path.addQuadCurve(to: CGPoint(x: right-baseR, y: h), controlPoint: CGPoint(x: right, y: h))
        path.addLine(to: CGPoint(x: left+baseR, y: h))
        path.addQuadCurve(to: CGPoint(x: left, y: h-baseR), controlPoint: CGPoint(x: left, y: h))
        path.addLine(to: CGPoint(x: left, y: rise+4))
        path.addCurve(to: CGPoint(x: 0, y: rise-shoulder), controlPoint1: CGPoint(x: left, y: rise-7),
                      controlPoint2: CGPoint(x: 0, y: rise-6))
        path.addLine(to: CGPoint(x: 0, y: r))
        path.addQuadCurve(to: CGPoint(x: r, y: 0), controlPoint: .zero)
        path.close()
        cap = path
        let center = max(font.lineHeight / 2, rise - key.height * 0.74)
        glyphRect = CGRect(x: 0, y: center - font.lineHeight/2, width: w, height: ceil(font.lineHeight))
        setNeedsDisplay()
    }

    override func drawText(in rect: CGRect) {
        fill.setFill()
        cap.fill()
        if let controlImage { controlImage.draw(in: glyphRect) } else { super.drawText(in: glyphRect) }
    }
}

/// Common English-layout alternates. The base stays under the original finger;
/// moving toward the free side of the keyboard selects the next character.
enum KeyboardAlternates {
    private static let letters = [
        "a":"àáâäæãåā", "c":"çćč", "e":"èéêëēėę", "i":"îïíīįì",
        "l":"ł", "n":"ñń", "o":"ôöòóœøōõ", "s":"ßśš", "u":"ûüùúū",
        "y":"ÿ", "z":"žźż", "?":"¿", "!":"¡"
    ]
    static func values(for key: String) -> [String] {
        guard let extras = letters[key.lowercased()] else { return [] }
        return [key] + extras.map {
            let c = String($0)
            return key != key.lowercased() ? (c == "ß" ? "ẞ" : c.uppercased()) : c
        }
    }
}

final class KeyboardAlternateStrip: UIView {
    private var labels: [UILabel] = []
    private var index: Int?
    private var slot: CGFloat = 0
    private var base = CGPoint.zero
    private var towardRight = true
    private var values: [String] = []
    private var keyFrame = CGRect.zero

    func present(_ values: [String], key: CGRect, in area: CGRect, palette: KeyboardPalette, scale: CGFloat) {
        labels.forEach { $0.removeFromSuperview() }
        labels = []; self.values = values; index = nil; keyFrame = key
        isUserInteractionEnabled = false
        isAccessibilityElement = false
        accessibilityElementsHidden = true
        backgroundColor = palette.key
        layer.cornerRadius = 11
        layer.cornerCurve = .continuous
        clipsToBounds = true
        base = CGPoint(x: key.midX, y: key.midY)
        towardRight = area.maxX - base.x >= base.x - area.minX
        slot = min(max(26, key.width), (area.width-12) / CGFloat(values.count))
        let width = slot * CGFloat(values.count)
        let start = towardRight ? base.x-slot/2 : base.x+slot/2-width
        let height = min(49, key.height+4)
        frame = CGRect(x: min(max(area.minX+6,start), area.maxX-6-width),
                       y: max(area.minY, key.minY-height-5), width: width, height: height)
        for (i,v) in values.enumerated() {
            let x = CGFloat(towardRight ? i : values.count-1-i)*slot
            let label = UILabel(frame: CGRect(x:x+1,y:3,width:slot-2,height:height-6))
            label.text=v; label.textAlignment = .center
            label.textColor=palette.text; label.font = .systemFont(ofSize: min(25*scale, slot-4))
            label.layer.cornerRadius=7; label.clipsToBounds=true
            addSubview(label); labels.append(label)
        }
        isHidden = false
        _ = select(at: base)
    }

    @discardableResult func select(at point: CGPoint) -> String? {
        guard !values.isEmpty, !isHidden, slot > 0 else { return nil }
        var next: Int?
        if point.y >= frame.minY-22, point.y <= keyFrame.maxY+13,
           point.x >= min(frame.minX, keyFrame.minX)-12, point.x <= max(frame.maxX, keyFrame.maxX)+12 {
            if frame.contains(point) {
                let column = min(values.count-1, max(0,Int((point.x-frame.minX)/slot)))
                next = towardRight ? column : values.count-1-column
            } else {
                let offset = (point.x-base.x)*(towardRight ? 1 : -1)
                next = min(values.count-1, max(0,Int((offset/slot).rounded())))
            }
        }
        if index != next {
            if let index { labels[index].backgroundColor = .clear; labels[index].textColor = tintColor }
            if let next { labels[next].backgroundColor = .systemBlue; labels[next].textColor = .white }
            index = next
        }
        return next.map { values[$0] }
    }
    func dismiss() { isHidden = true; index = nil; values = []; labels.forEach { $0.removeFromSuperview() }; labels = [] }
}
