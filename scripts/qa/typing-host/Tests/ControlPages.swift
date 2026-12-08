import XCTest
final class ControlPages: XCTestCase {
  func testApplePages() { probe(apple: true) }
  func testVyrraPages() { probe(apple: false) }
  private func probe(apple: Bool) {
    let app = XCUIApplication()
    app.launchArguments = apple ? ["--apple-reference"] : []
    for action in ["ABC", "more", "number"] {
      app.launch()
      let field = app.textViews["blank-editor"], all = app.descendants(matching: .any)
      XCTAssertTrue(field.waitForExistence(timeout: 4))
      let menu = all.matching(identifier: "Vyrra keyboard menu").firstMatch
      if apple { XCTAssertFalse(menu.exists) } else { XCTAssertTrue(menu.waitForExistence(timeout: 4)) }
      func key(_ name: String) -> XCUIElement {
        all.matching(NSPredicate(format: "label ==[c] %@", name)).firstMatch
      }
      func center(_ name: String) -> CGPoint {
        let k=key(name); XCTAssertTrue(k.waitForExistence(timeout: 3)); let f=k.frame
        return .init(x: f.midX, y: f.midY)
      }
      func at(_ p: CGPoint) -> XCUICoordinate {
        app.coordinate(withNormalizedOffset:.zero).withOffset(.init(dx:p.x,dy:p.y))
      }
      let q=center("q"), shift=center("Shift"), next=CGPoint(x:q.x+12, y:center("Return").y)
      at(next).tap()
      XCTAssertTrue(key("1").waitForExistence(timeout: 2))
      if action == "number" { at(shift).tap() }
      if action != "ABC" {
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = (apple ? "Apple" : "Vyrra") + (action == "number" ? " alternate symbols" : " numbers page")
        shot.lifetime = .keepAlways; add(shot)
      }
      at(action == "ABC" ? next : shift).press(forDuration: 0.32, thenDragTo: at(q))
      let output = field.value as? String ?? ""
      let letters = key("q").exists, digits = key("1").exists
      print("PAGE RESULT", apple ? "Apple" : "Vyrra", action, "text", output.debugDescription,
            "letters", letters, "digits", digits)
      XCTAssertEqual(output, action == "ABC" ? "q" : "[")
      XCTAssertFalse(letters)
      XCTAssertEqual(digits, action != "number", "The origin page must be restored after a slide")
      app.terminate()
    }
  }
}
