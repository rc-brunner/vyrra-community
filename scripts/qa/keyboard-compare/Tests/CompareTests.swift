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
}
