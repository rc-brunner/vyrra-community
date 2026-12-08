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
    XCTAssertEqual(field.value as? String, "aa", "Keep the insertion point when changing keyboards")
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

  func testSpaceDeleteReturnAndBothPagesInTheSameEditor() {
    let app = XCUIApplication()
    for mode in ["Apple", "Vyrra"] {
      app.launch()
      let field = app.textViews["blank-editor"]
      XCTAssertTrue(field.waitForExistence(timeout: 6))
      if mode == "Vyrra" { app.buttons["Vyrra"].tap() }
      let all = app.descendants(matching: .any)
      func center(_ name: String) -> CGPoint {
        let el = all.matching(NSPredicate(format: "label ==[c] %@", name)).firstMatch
        XCTAssertTrue(el.waitForExistence(timeout: 4), name)
        return CGPoint(x: el.frame.midX, y: el.frame.midY)
      }
      func press(_ point: CGPoint) {
        app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: point.x, dy: point.y)).press(forDuration: 0.16)
      }
      let q = center("q"), enter = center("Return"), page = CGPoint(x: q.x + 14, y: enter.y)
      press(center("g"))
      press(CGPoint(x: app.frame.midX, y: enter.y)); XCTAssertEqual(field.value as? String, "g ")
      press(center("Delete")); XCTAssertEqual(field.value as? String, "g")
      press(enter); XCTAssertEqual(field.value as? String, "g\n")
      press(page); press(q); press(page); press(center("t"))
      XCTAssertEqual(field.value as? String, "g\n1t", mode)
      app.terminate()
    }
  }

  func testHeldDeleteStopsAndHeldSpaceMovesWithoutTypingASpace() {
    let app = XCUIApplication()
    let sample = "small rocks small rocks"
    var reference = [String: String]()
    for mode in ["Apple", "Vyrra"] {
      app.launchArguments = ["--control-sample"]
      for action in ["delete", "cursor"] {
        app.launch()
        let field = app.textViews["blank-editor"]
        XCTAssertTrue(field.waitForExistence(timeout: 6))
        if mode == "Vyrra" { app.buttons["Vyrra"].tap() }
        let all = app.descendants(matching: .any)
        func center(_ name: String) -> CGPoint {
          let el = all.matching(NSPredicate(format: "label ==[c] %@", name)).firstMatch
          XCTAssertTrue(el.waitForExistence(timeout: 4), name)
          return CGPoint(x: el.frame.midX, y: el.frame.midY)
        }
        func at(_ p: CGPoint) -> XCUICoordinate {
          app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: p.x, dy: p.y))
        }
        XCTAssertEqual(field.value as? String, sample)
        if action == "delete" {
          at(center("Delete")).press(forDuration: 0.95)
          let result = field.value as? String ?? ""
          XCTAssertTrue(sample.hasPrefix(result)); XCTAssertLessThan(result.count, sample.count - 1)
          at(center("g")).press(forDuration: 0.14)
          XCTAssertEqual(field.value as? String, result + "g")
          if mode == "Apple" { reference[action] = result } else { XCTAssertEqual(result, reference[action]) }
          print("HELD DELETE", mode, sample.count-result.count)
        } else {
          let y = center("Return").y, start = CGPoint(x: app.frame.midX, y: y)
          at(start).press(forDuration: 0.70, thenDragTo: at(CGPoint(x: start.x-45, y: y)),
                          withVelocity: .slow, thenHoldForDuration: 0.15)
          XCTAssertEqual(field.value as? String, sample)
          at(center("g")).press(forDuration: 0.14)
          let result = field.value as? String ?? ""
          XCTAssertEqual(result.filter { $0 != "g" }, sample)
          XCTAssertFalse(result.hasSuffix("g"), "The cursor must move to the left")
          if mode == "Apple" { reference[action] = result } else { XCTAssertEqual(result, reference[action]) }
          print("HELD SPACE", mode, result)
        }
        app.terminate()
      }
    }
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
