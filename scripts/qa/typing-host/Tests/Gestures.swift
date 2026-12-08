import XCTest

final class Gestures: XCTestCase {
  func testSystemModifierGestures() { run(apple: true) }
  func testExtensionModifierGestures() { run(apple: false) }
  func run(apple: Bool) {
    let app = XCUIApplication()
    if apple { app.launchArguments = ["--apple-reference"] }
    app.launch()
    let field = app.textViews["blank-editor"]
    XCTAssertTrue(field.waitForExistence(timeout: 6))
    let all = app.descendants(matching: .any)
    func key(_ s: String) -> XCUIElement {
      all.matching(NSPredicate(format: "label ==[c] %@", s)).firstMatch
    }
    func at(_ p: CGPoint) -> XCUICoordinate {
      app.coordinate(withNormalizedOffset: .zero).withOffset(.init(dx: p.x, dy: p.y))
    }
    func center(_ s: String) -> CGPoint {
      let r = key(s).frame
      return .init(x: r.midX, y: r.midY)
    }
    let menu = all.matching(identifier: "Vyrra keyboard menu").firstMatch
    if !apple {
      XCTAssertTrue(menu.waitForExistence(timeout: 3))
    } else {
      XCTAssertFalse(menu.exists)
    }
    guard apple != menu.exists else { return }
    let e = center("e")
    let step = center("r").x - e.x
    at(e).press(forDuration: 0.6, thenDragTo: at(CGPoint(x: e.x + step, y: e.y - 13)))
    let marked = field.value as? String ?? ""
    print("ACCENT_RESULT \(apple) \(marked)")
    XCTAssertEqual(marked.count, 1)
    XCTAssertNotEqual(marked.lowercased(), "e")
    at(center("Shift")).press(forDuration: 0.12, thenDragTo: at(center("g")))
    XCTAssertEqual(field.value as? String, marked + "G")
    let q = center("q")
    let enter = center("Return")
    let number = CGPoint(x: q.x + 18, y: enter.y)
    at(number).press(forDuration: 0.18, thenDragTo: at(q))
    XCTAssertEqual(field.value as? String, marked + "G1")
    XCTAssertTrue(key("g").exists)
    at(center("g")).tap()
    XCTAssertEqual(field.value as? String, marked + "G1g")

  }
}
