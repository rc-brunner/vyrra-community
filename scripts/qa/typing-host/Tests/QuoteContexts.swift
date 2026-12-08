import XCTest

final class QuoteContexts: XCTestCase {
  func testAppleContexts() { inspect(apple: true) }
  func testExtensionContexts() { inspect(apple: false) }
  private func inspect(apple: Bool) {
    let app = XCUIApplication()
    let cases:[(String,String,Bool,String)]=[("empty","",false,""),("beginning","",true,""),("word","desk",false,""),("word","desk",true,""),("space","hi ",false,""),("space","hi ",true,""),("punct","hi!",false,""),("punct","hi!",true,""),("at","@",true,""),("colon","note:",true,""),("inside","“hi!",true,""),("dash","hi—",true,""),("straight","desk",false,"--straight"),("straight","desk",true,"--straight"),("url","path",false,"--url")]
    for (name, seed, double, option) in cases {
      app.launchArguments = (apple ? ["--apple-reference"] : []) + ["--sample",seed] + (option.isEmpty ? [] : [option])
      app.launch()
      let field=app.textViews["blank-editor"], all = app.descendants(matching:.any)
      XCTAssertTrue(field.waitForExistence(timeout:5))
      func el(_ s:String)->XCUIElement{all.matching(NSPredicate(format:"label ==[c] %@",s)).firstMatch}
      func tap(_ x:CGFloat,_ y:CGFloat){app.coordinate(withNormalizedOffset:.zero).withOffset(.init(dx:x,dy:y)).tap()}
      let q=el("q").frame, r=el("Return").frame, shift=el("Shift").frame, a=el("a").frame
      tap(q.midX+12,r.midY)
      tap(double ? app.frame.width*0.952 : app.frame.width*0.774,double ? a.midY : shift.midY)
      print("QUOTERESULT", apple ? "Apple" : "Vyrra",name, double ? "double" : "single", (field.value as? String)?.debugDescription ?? "nil","letters",el("q").exists)
      let expected: String
      if option == "--straight" || option == "--url" {
        expected = double ? "\"" : "'"
      } else if ["empty","beginning","space","at","dash"].contains(name) {
        expected = double ? "“" : "‘"
      } else {
        expected = double ? "”" : "’"
      }
      XCTAssertEqual(field.value as? String, seed + expected, "\(name) in \(apple ? "Apple" : "Vyrra")")
      XCTAssertEqual(el("q").exists, !double, "Only the apostrophe brings the letters back")
      app.terminate()
    }
  }
}
