import XCTest

final class Controls: XCTestCase {
  func testAppleControlFeedback() { measure(apple: true) }
  func testVyrraControlFeedback() { measure(apple: false) }
  private func measure(apple: Bool) {
    XCUIDevice.shared.orientation = .portrait
    let app = XCUIApplication()
    app.launchArguments = apple ? ["--measure-keys","--apple-reference"] : ["--measure-keys"]
    app.launch()
    let field = app.textViews["blank-editor"]
    XCTAssertTrue(field.waitForExistence(timeout: 8))
    let menu = app.descendants(matching: .any).matching(identifier:"Vyrra keyboard menu").firstMatch
    if apple { XCTAssertFalse(menu.exists) } else { XCTAssertTrue(menu.waitForExistence(timeout: 4)) }
    func key(_ label: String) -> XCUIElement { app.descendants(matching: .any).matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch }
    func center(_ label: String) -> CGPoint {
      let el=key(label); XCTAssertTrue(el.waitForExistence(timeout: 2), label)
      let r=el.frame; return CGPoint(x:r.midX,y:r.midY)
    }
    func at(_ point: CGPoint) -> XCUICoordinate {
      app.coordinate(withNormalizedOffset:.zero).withOffset(.init(dx:point.x,dy:point.y))
    }
    func shot(_ label: String) { let a=XCTAttachment(screenshot:XCUIScreen.main.screenshot()); a.name=(apple ? "Apple " : "Vyrra ")+label; a.lifetime = .keepAlways; add(a) }
    for name in ["q","a","g","z","Return","Shift","Delete"] { print("CONTROLFRAME \(apple) \(name) \(key(name).frame)") }
    let q=center("q"), r=center("Return"), g=center("g"), del=center("Delete"), sh=center("Shift")
    let space=CGPoint(x:app.frame.midX,y:r.y), mode=CGPoint(x:q.x+16,y:r.y)
    let next=app.buttons["Next test marker"]
    shot("portrait rest")
    // The marker supplies a frame-accurate delimiter in the simulator recording.
    // The pause leaves both the resting and pressed face in each interval.
    for (i,p) in [g,space,del,r,sh,mode,q,mode].enumerated() {
      next.tap(); XCTAssertEqual(next.value as? String,String(i+1))
      print("CONTROLPOINT \(apple) phase \(i+1) \(p)")
      at(p).press(forDuration:0.25)
      if i==0 { XCTAssertEqual(field.value as? String,"g") }
      if i==1 { XCTAssertEqual(field.value as? String,"g ") }
      if i==2 { XCTAssertEqual(field.value as? String,"g") }
      if i==3 { XCTAssertEqual(field.value as? String,"g\n") }
    }
    XCTAssertEqual(field.value as? String,"g\n1")
    next.tap()
  }
}
