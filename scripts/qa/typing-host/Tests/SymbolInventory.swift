import XCTest

final class SymbolInventory: XCTestCase {
  struct Sample: Equatable {
    var text: String
    var returnedToLetters: Bool
  }
  func testAllNumberAndSymbolKeysAndThePageAfterTypingAnApostrophe() throws {
    let apple = try read(apple: true), vyrra = try read(apple: false)
    for (name, reference) in apple.sorted(by: { $0.key < $1.key }) {
      XCTAssertEqual(vyrra[name], reference, name)
    }
  }
  private func read(apple: Bool) throws -> [String: Sample] {
    let app = XCUIApplication()
    app.launchArguments = apple ? ["--apple-reference"] : []
    app.launch()
    let field = app.textViews["blank-editor"], all = app.descendants(matching: .any)
    XCTAssertTrue(field.waitForExistence(timeout: 5))
    func element(_ label: String) -> XCUIElement {
      all.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
    }
    XCTAssertEqual(all.matching(identifier:"Vyrra keyboard menu").firstMatch.exists, !apple)
    func center(_ name: String) -> CGPoint {
      let r = element(name).frame
      return CGPoint(x:r.midX, y:r.midY)
    }
    let q = center("q"), w = center("w"), a = center("a"), shift = center("Shift"), ret = center("Return")
    let step = w.x - q.x, next = CGPoint(x:q.x + 12, y:ret.y)
    let side = apple ? "Apple" : "Vyrra"
    func tap(_ p: CGPoint) { app.coordinate(withNormalizedOffset:.zero).withOffset(.init(dx:p.x,dy:p.y)).tap() }
    var answer: [String:Sample] = [:]
    func observe(_ name: String) {
      answer[name] = Sample(text:field.value as? String ?? "", returnedToLetters:element("q").exists)
      print("SYMBOL INVENTORY",side,name,answer[name]!)
    }
    tap(center("i")); tap(next)
    tap(CGPoint(x:app.frame.width * 0.774, y:shift.y))
    observe("contraction apostrophe after i")
    if !element("1").exists { tap(next) }
    // All ten keys on each of the two complete rows, followed by the five
    // interior punctuation keys. Fractions use the common 15 Plus geometry.
    for (name, alt) in [("numbers",false),("alternate",true)] {
      if !element("1").exists { tap(next) }
      if alt { tap(shift) }
      for (row,y) in [q.y,a.y].enumerated() {
        for i in 0..<10 { tap(CGPoint(x:q.x+step*CGFloat(i),y:y)) }
        observe(name+" row "+String(row+1))
      }
      for fraction in [0.225,0.363,0.5,0.637,0.774] {
        tap(CGPoint(x:app.frame.width*fraction,y:shift.y))
      }
      observe(name+" row 3")
    }
    app.terminate()
    return answer
  }
}
