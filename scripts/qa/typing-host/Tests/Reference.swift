import XCTest

final class Reference: XCTestCase {
  func testAppleLandscape() throws {
    XCUIDevice.shared.orientation = .landscapeLeft
    defer { XCUIDevice.shared.orientation = .portrait }
    try sample(apple: true)
  }
  func testVyrraLandscape() throws {
    XCUIDevice.shared.orientation = .landscapeLeft
    defer { XCUIDevice.shared.orientation = .portrait }
    try sample(apple: false)
  }
  func testApple() throws { try sample(apple: true) }
  func testVyrra() throws { try sample(apple: false) }
  private func sample(apple: Bool) throws {
    let app = XCUIApplication()
    if apple { app.launchArguments.append("--apple-reference") }
    app.launch()
    let f = app.textViews["blank-editor"]
    XCTAssertTrue(f.waitForExistence(timeout: 6))
    f.tap()
    let all = app.descendants(matching: .any)
    let menu = all.matching(identifier: "Vyrra keyboard menu").firstMatch
    func key(_ name: String) -> XCUIElement {
      all.matching(NSPredicate(format: "label ==[c] %@", name)).firstMatch
    }
    let wasVyrra = menu.waitForExistence(timeout: 1.2)
    func globe() -> XCUIElement {
      all.matching(
        NSPredicate(
          format:
            "label CONTAINS[c] 'next keyboard' OR label CONTAINS[c] 'switch keyboard' OR label ==[c] 'globe'"
        )
      ).firstMatch
    }
    defer { if !apple && !wasVyrra && menu.exists && globe().exists { globe().tap() } }
    if !apple {
      for _ in 0..<3 where !menu.exists {
        guard globe().exists else { break }
        globe().press(forDuration: 0.65)
        let item = all.matching(
          NSPredicate(format: "label CONTAINS[c] 'Vyrra' AND NOT label CONTAINS[c] 'menu'")
        ).firstMatch
        if item.waitForExistence(timeout: 1.5) { item.tap() } else { globe().tap() }
        _ = menu.waitForExistence(timeout: 1.2)
      }
    }
    XCTAssertEqual(menu.exists, !apple)
    guard menu.exists == !apple else { return }
    let id = apple ? "Apple" : "Vyrra"
    for k in ["q", "w", "p", "a", "g", "l", "z", "m", "Shift", "Delete", "Space", "Return", "123"] {
      let element = key(k)
      if element.exists { print("KEYFRAME \(id) \(k) \(element.frame)") }
    }
    let shot = XCTAttachment(screenshot: app.screenshot())
    shot.name = "\(id) keyboard at rest"
    shot.lifetime = .keepAlways
    add(shot)
    for k in ["g", "q", "p"] {
      let el = key(k)
      XCTAssertTrue(el.exists)
      app.coordinate(withNormalizedOffset: .zero).withOffset(
        CGVector(dx: el.frame.midX, dy: el.frame.midY)
      ).press(forDuration: 0.19)
    }
    let g = key("g").frame
    app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: g.midX, dy: g.midY)).tap()
    XCTAssertEqual((f.value as? String)?.lowercased(), "gqpg")
  }
}
