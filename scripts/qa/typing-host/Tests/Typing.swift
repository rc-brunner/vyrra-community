import XCTest

final class Typing: XCTestCase {
  func testPressSlideCancelAndWideSpaceInHostEditor() throws {
    let app = XCUIApplication()
    app.launch()
    let f = app.textViews["blank-editor"]
    XCTAssertTrue(f.waitForExistence(timeout: 6))
    f.tap()
    let all = app.descendants(matching: .any)
    let menu = all.matching(identifier: "Vyrra keyboard menu").firstMatch
    func globe() -> XCUIElement {
      all.matching(
        NSPredicate(
          format:
            "label CONTAINS[c] 'next keyboard' OR label CONTAINS[c] 'switch keyboard' OR label ==[c] 'globe'"
        )
      ).firstMatch
    }
    let wasVyrra = menu.waitForExistence(timeout: 1.5)
    defer { if !wasVyrra && menu.exists && globe().exists { globe().tap() } }
    for _ in 0..<3 where !menu.exists {
      guard globe().exists else { break }
      globe().press(forDuration: 0.7)
      let item = all.matching(
        NSPredicate(format: "label CONTAINS[c] 'Vyrra' AND NOT label CONTAINS[c] 'menu'")
      ).firstMatch
      if item.waitForExistence(timeout: 1.5) { item.tap() } else { globe().tap() }
      _ = menu.waitForExistence(timeout: 1.5)
    }
    if !menu.exists { print("Typing host accessibility tree: \(app.debugDescription)") }
    XCTAssertTrue(menu.exists, "The actual Vyrra extension must be visible")
    guard menu.exists else { return }
    func key(_ name: String) -> XCUIElement {
      all.matching(NSPredicate(format: "label ==[c] %@", name)).firstMatch
    }
    let a = key("a")
    let s = key("s")
    let d = key("d")
    let space = key("Space")
    XCTAssertTrue(a.exists && s.exists && d.exists && space.exists)
    a.tap()
    s.tap()
    d.tap()
    XCTAssertEqual((f.value as? String)?.lowercased(), "asd")
    space.coordinate(withNormalizedOffset: CGVector(dx: 0.97, dy: 0.08)).tap()
    a.press(forDuration: 0.2, thenDragTo: s)
    XCTAssertEqual((f.value as? String)?.lowercased(), "asd s")
    a.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).press(
      forDuration: 0.2, thenDragTo: f.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)))
    XCTAssertEqual((f.value as? String)?.lowercased(), "asd s")
    let shot = XCTAttachment(screenshot: app.screenshot())
    shot.name = "Real Vyrra keyboard in blank host"
    shot.lifetime = .keepAlways
    add(shot)
  }
}
