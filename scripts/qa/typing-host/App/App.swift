import UIKit

@main final class Delegate: UIResponder, UIApplicationDelegate {
  func application(
    _ application: UIApplication,
    shouldAllowExtensionPointIdentifier id: UIApplication.ExtensionPointIdentifier
  ) -> Bool {
    !(id == .keyboard && ProcessInfo.processInfo.arguments.contains("--apple-reference"))
  }
  func application(
    _ application: UIApplication, configurationForConnecting session: UISceneSession,
    options: UIScene.ConnectionOptions
  ) -> UISceneConfiguration {
    let config = UISceneConfiguration(name: "Typing check", sessionRole: session.role)
    config.delegateClass = TypingScene.self
    return config
  }
}
final class TypingScene: UIResponder, UIWindowSceneDelegate {
  var window: UIWindow?
  func scene(
    _ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions
  ) {
    guard let scene = scene as? UIWindowScene else { return }
    let window = UIWindow(windowScene: scene)
    window.rootViewController = Editor()
    self.window = window
    window.makeKeyAndVisible()
  }
}
final class Editor: UIViewController, UITextViewDelegate {
  private let commitMarker = UIView()
  private let clock = UILabel()
  private var firstEdit: TimeInterval?
  private var edits: [String] = []
  func textViewDidChange(_ textView: UITextView) {
    if clock.superview != nil {
      let now = ProcessInfo.processInfo.systemUptime
      if firstEdit == nil { firstEdit = now }
      edits.append("\(Int(((now - (firstEdit ?? now))*1000).rounded()))/\(textView.text.count)")
      clock.accessibilityValue = edits.joined(separator: ",")
    }
    let colors: [UIColor] = [.black, .red, .green, .blue, .purple]
    commitMarker.backgroundColor = colors[textView.text.count % colors.count]
  }
  let field = UITextView()
  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    field.translatesAutoresizingMaskIntoConstraints = false
    field.accessibilityIdentifier = "blank-editor"
    let args = ProcessInfo.processInfo.arguments
    if let i = args.firstIndex(of: "--sample"), i + 1 < args.count {
      field.text = args[i+1]
      if args.contains("--straight") { field.smartQuotesType = .no; field.smartDashesType = .no }
      if args.contains("--url") { field.keyboardType = .URL }
      field.selectedRange = NSRange(location: (field.text as NSString).length, length: 0)
    }
    field.autocorrectionType = .no
    field.autocapitalizationType = .none
    field.font = .systemFont(ofSize: 21)
    field.delegate = self
    if ProcessInfo.processInfo.arguments.contains("--control-clock") {
      field.text = String(repeating: "small rocks ", count: 8)
      field.selectedRange = NSRange(location: (field.text as NSString).length, length: 0)
      clock.frame = CGRect(x: 15, y: 158, width: 180, height: 20)
      clock.text = "Test edits"; clock.isAccessibilityElement = true
      clock.accessibilityIdentifier = "test-edit-clock"; clock.accessibilityValue = ""
      view.addSubview(clock)
    }
    commitMarker.frame = CGRect(x: 20, y: 220, width: 24, height: 24)
    commitMarker.backgroundColor = .black
    view.addSubview(commitMarker)
    view.addSubview(field)
    if ProcessInfo.processInfo.arguments.contains("--measure-keys") {
      let marker = UIButton(type: .custom)
      marker.frame = CGRect(x: 90, y: 202, width: 50, height: 40)
      marker.accessibilityLabel = "Next test marker"
      var phase = 0
      func paint() {
        marker.backgroundColor = UIColor(red: CGFloat(phase)/12, green: 0.74, blue: 0.27, alpha: 1)
        marker.accessibilityValue = String(phase)
      }
      paint()
      marker.addAction(UIAction { _ in phase += 1; paint() }, for: .touchUpInside)
      view.addSubview(marker)
    }
    NSLayoutConstraint.activate([
      field.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 20),
      field.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -20),
      field.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 16),
      field.heightAnchor.constraint(equalToConstant: 130),
    ])
  }
  override func viewDidAppear(_ animated: Bool) {
    super.viewDidAppear(animated)
    field.becomeFirstResponder()
  }
}
