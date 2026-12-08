import XCTest

final class ControlTiming: XCTestCase {
  func testSystemDeleteTiming() { measure(apple: true) }
  func testExtensionDeleteTiming() { measure(apple: false) }
  private func measure(apple: Bool) {
    let app = XCUIApplication()
    app.launchArguments = ["--control-clock"] + (apple ? ["--apple-reference"] : [])
    for duration in [0.95, 2.7] {
      app.launch()
      let field = app.textViews["blank-editor"], all = app.descendants(matching: .any)
      XCTAssertTrue(field.waitForExistence(timeout: 6))
      let menu = all.matching(identifier: "Vyrra keyboard menu").firstMatch
      if apple { XCTAssertFalse(menu.exists) } else { XCTAssertTrue(menu.waitForExistence(timeout: 4)) }
      let del = all.matching(NSPredicate(format: "label ==[c] 'Delete'")).firstMatch
      XCTAssertTrue(del.waitForExistence(timeout: 3))
      let p = del.frame
      app.coordinate(withNormalizedOffset: .zero).withOffset(.init(dx: p.midX, dy: p.midY)).press(forDuration: duration)
      let value = all.matching(identifier: "test-edit-clock").firstMatch.value as? String ?? ""
      print("DELETE CLOCK", apple ? "Apple" : "Vyrra", duration, value)
      let edits = value.split(separator: ",").compactMap { event -> (Double, Int)? in
        let pair = event.split(separator: "/")
        guard pair.count == 2, let time = Double(pair[0]), let length = Int(pair[1]) else { return nil }
        return (time, length)
      }
      XCTAssertGreaterThan(edits.count, 2)
      if ProcessInfo.processInfo.operatingSystemVersion.majorVersion == 26, edits.count > 2 {
        XCTAssertEqual(edits[1].0, 500, accuracy: 85)
        XCTAssertEqual(edits[2].0 - edits[1].0, 100, accuracy: 40)
        if duration < 1 {
          XCTAssertEqual(edits.last?.1, 91, "A 0.95-second hold deletes five characters from the sample")
        } else {
          XCTAssertEqual(edits.last?.1, 65, "A sustained hold switches from single characters to words")
        }
      }
      app.terminate()
    }
  }
}
