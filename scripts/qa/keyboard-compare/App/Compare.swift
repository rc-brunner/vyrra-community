import UIKit

@main final class CompareApp: UIResponder, UIApplicationDelegate {
  func application(
    _ application: UIApplication,
    shouldAllowExtensionPointIdentifier id: UIApplication.ExtensionPointIdentifier
  ) -> Bool { id != .keyboard }
  func application(
    _ application: UIApplication, configurationForConnecting session: UISceneSession,
    options: UIScene.ConnectionOptions
  ) -> UISceneConfiguration {
    let config = UISceneConfiguration(name: "Compare", sessionRole: session.role)
    config.delegateClass = CompareScene.self
    return config
  }
}
final class CompareScene: UIResponder, UIWindowSceneDelegate {
  var window: UIWindow?
  func scene(
    _ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions
  ) {
    guard let scene = scene as? UIWindowScene else { return }
    let window = UIWindow(windowScene: scene)
    window.rootViewController = CompareEditor()
    self.window = window
    window.makeKeyAndVisible()
  }
}
/// A test-only, memory-only proxy for this one blank editor.
final class CompareProxy: NSObject, UITextDocumentProxy {
  weak var field: UITextView?
  let documentIdentifier = UUID()
  var string: NSString { (field?.text ?? "") as NSString }
  var selection: NSRange { field?.selectedRange ?? NSRange(location: 0, length: 0) }
  var documentContextBeforeInput: String? {
    string.substring(to: min(selection.location, string.length))
  }
  var documentContextAfterInput: String? {
    string.substring(from: min(NSMaxRange(selection), string.length))
  }
  var selectedText: String? {
    guard selection.length > 0 else { return nil }
    return string.substring(with: selection)
  }
  var documentInputMode: UITextInputMode? { nil }
  var keyboardType: UIKeyboardType = .default
  var autocapitalizationType: UITextAutocapitalizationType = .none
  var returnKeyType: UIReturnKeyType = .default
  var hasText: Bool { field?.hasText == true }
  func insertText(_ text: String) { field?.insertText(text) }
  func deleteBackward() { field?.deleteBackward() }
  func adjustTextPosition(byCharacterOffset offset: Int) {
    guard let field, let range = field.selectedTextRange,
      let target = field.position(from: range.start, offset: offset)
    else { return }
    field.selectedTextRange = field.textRange(from: target, to: target)
  }
  func setMarkedText(_ markedText: String, selectedRange: NSRange) {
    field?.setMarkedText(markedText, selectedRange: selectedRange)
  }
  func unmarkText() { field?.unmarkText() }
}
final class CompareKeys: KeyboardViewController {
  let localDocument = CompareProxy()
  override var textDocumentProxy: UITextDocumentProxy { localDocument }
  override var hasFullAccess: Bool { false }
  override var needsInputModeSwitchKey: Bool { false }
  override func readSharedPayload() -> (hasSharedContainer: Bool, payload: KeyboardSharedPayload?) {
    (false, nil)
  }
  override func readKeyboardAppearance() -> KeyboardAppearancePreferences? {
    KeyboardAppearancePreferences()
  }
}
final class CompareEditor: UIViewController, UITextViewDelegate {
  let field = UITextView(), candidate = CompareKeys()
  let mode = UISegmentedControl(items: ["Apple", "Vyrra"])
  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    mode.selectedSegmentIndex = 0
    mode.addTarget(self, action: #selector(changeMode), for: .valueChanged)
    field.font = .preferredFont(forTextStyle: .body)
    field.autocorrectionType = .no
    field.autocapitalizationType = .none
    field.accessibilityIdentifier = "blank-editor"
    field.delegate = self
    if ProcessInfo.processInfo.arguments.contains("--control-sample") {
      field.text = "small rocks small rocks"
      field.selectedRange = NSRange(location: (field.text as NSString).length, length: 0)
    }
    candidate.localDocument.field = field
    let instructions = UILabel()
    instructions.text = "Try a test phrase with each keyboard. Nothing is saved."
    instructions.font = .preferredFont(forTextStyle: .footnote)
    instructions.textColor = .secondaryLabel
    instructions.numberOfLines = 0
    let stack = UIStackView(arrangedSubviews: [mode, instructions, field])
    stack.axis = .vertical
    stack.spacing = 10
    stack.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(stack)
    NSLayoutConstraint.activate([
      stack.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 16),
      stack.trailingAnchor.constraint(
        equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -16),
      stack.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 12),
      field.heightAnchor.constraint(equalToConstant: 82),
    ])
  }
  @objc func changeMode() {
    // Finish the system keyboard's inline composition before replacing this
    // test editor's input view. Keep the same insertion point for both modes.
    field.unmarkText()
    let selection = field.selectedRange
    if mode.selectedSegmentIndex == 1 {
      addChild(candidate)
      let panel = candidate.view!
      view.addSubview(panel)
      panel.translatesAutoresizingMaskIntoConstraints = false
      NSLayoutConstraint.activate([
        panel.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor),
        panel.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor),
        panel.bottomAnchor.constraint(
          equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -36),
      ])
      candidate.didMove(toParent: self)
      field.inputView = UIView(frame: CGRect(x: 0, y: 0, width: 1, height: 1))
    } else {
      candidate.willMove(toParent: nil)
      candidate.view.removeFromSuperview()
      candidate.removeFromParent()
      field.inputView = nil
    }
    field.reloadInputViews()
    if !field.isFirstResponder { field.becomeFirstResponder() }
    field.selectedRange = selection
    candidate.textDidChange(nil)
  }
  func textViewDidChange(_ textView: UITextView) {
    if mode.selectedSegmentIndex == 1 { candidate.textDidChange(nil) }
  }
  override func viewDidAppear(_ animated: Bool) {
    super.viewDidAppear(animated)
    field.becomeFirstResponder()
  }
}
