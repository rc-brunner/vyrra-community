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
  func textViewDidChange(_ textView: UITextView) {
    let colors: [UIColor] = [.black, .red, .green, .blue, .purple]
    commitMarker.backgroundColor = colors[textView.text.count % colors.count]
  }
  let field = UITextView()
  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    field.translatesAutoresizingMaskIntoConstraints = false
    field.accessibilityIdentifier = "blank-editor"
    field.autocorrectionType = .no
    field.autocapitalizationType = .none
    field.font = .systemFont(ofSize: 21)
    field.delegate = self
    commitMarker.frame = CGRect(x: 20, y: 220, width: 24, height: 24)
    commitMarker.backgroundColor = .black
    view.addSubview(commitMarker)
    view.addSubview(field)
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
