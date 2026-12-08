import XCTest

final class CompareTests: XCTestCase {
  func testTypeInSameBlankEditorWithBothKeyboards() {
    let app = XCUIApplication()
    app.launch()
    let field = app.textViews["blank-editor"]
    XCTAssertTrue(field.waitForExistence(timeout: 6))
    func point(_ letter: String) -> XCUICoordinate {
      let key = app.descendants(matching: .any).matching(
        NSPredicate(format: "label ==[c] %@", letter)
      ).firstMatch
      let box = key.frame
      return app.coordinate(withNormalizedOffset: .zero).withOffset(
        CGVector(dx: box.midX, dy: box.midY))
    }
    point("a").tap()
    XCTAssertEqual(field.value as? String, "a")
    app.buttons["Vyrra"].tap()
    XCTAssertTrue(
      app.descendants(matching: .any).matching(identifier: "Vyrra keyboard menu").firstMatch
        .waitForExistence(timeout: 3))
    point("a").tap()
    point("s").tap()
    point("d").tap()
    XCTAssertEqual(field.value as? String, "aasd")
    let shot = XCTAttachment(screenshot: app.screenshot())
    shot.name = "Physical or simulated A-B editor"
    shot.lifetime = .keepAlways
    add(shot)
    app.buttons["Apple"].tap()
    point("g").tap()
    XCTAssertEqual(field.value as? String, "aasdg")
  }

  func testAccentShiftAndNumbersInBothModes() {
    let app = XCUIApplication()
    var output = [String]()
    for mode in ["Apple", "Vyrra"] {
      app.launch()
      let field = app.textViews["blank-editor"]
      XCTAssertTrue(field.waitForExistence(timeout: 6))
      if mode == "Vyrra" { app.buttons["Vyrra"].tap() }
      let elements = app.descendants(matching: .any)
      let menu = elements.matching(identifier: "Vyrra keyboard menu").firstMatch
      if mode == "Vyrra" { XCTAssertTrue(menu.waitForExistence(timeout: 4)) }
      else { XCTAssertFalse(menu.exists) }
      func center(_ label: String) -> CGPoint {
        let element = elements.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
        XCTAssertTrue(element.waitForExistence(timeout: 3))
        let frame = element.frame
        return CGPoint(x: frame.midX, y: frame.midY)
      }
      func point(_ position: CGPoint) -> XCUICoordinate {
        app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: position.x, dy: position.y))
      }
      let e = center("e")
      point(e).press(forDuration: 0.6, thenDragTo: point(CGPoint(x: center("r").x, y: e.y - 13)))
      point(center("Shift")).press(forDuration: 0.12, thenDragTo: point(center("g")))
      let q = center("q")
      point(CGPoint(x: q.x + 18, y: center("Return").y)).press(forDuration: 0.18, thenDragTo: point(q))
      point(center("g")).tap()
      let result = field.value as? String ?? ""
      XCTAssertEqual(result, "èG1g")
      output.append(result)
      let shot = XCTAttachment(screenshot: app.screenshot())
      shot.name = "\(mode) gesture result"
      shot.lifetime = .keepAlways
      add(shot)
      app.terminate()
    }
    XCTAssertEqual(output, ["èG1g", "èG1g"])
  }
}
