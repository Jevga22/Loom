import XCTest
@testable import LoomCompiler
import LoomCore

final class PreludeFunctionTests: XCTestCase {
    func testFuncsAreReachedThroughComponentsAndOtherFamilies() throws {
        let bundle = LoomPreludeBundle(core: "func thrice(x) = x * 3\ncomponent Plain(title) { Text(title) }\ncomponent Sum() { Plain(title: \"\\(thrice(2))\") }", families: [
            .init(name: "rows", text: "component Row() { Sum() }\ncomponent Other() { Plain(title: \"\\(unused(1))\") }"),
            .init(name: "sums", text: "func unused(x) = x + 1\nfunc total(x) = thrice(x) + 1"),
        ])
        func functions(_ source: String) throws -> Set<String> {
            let document = try LoomCompiler.compile(source, prelude: bundle.text)
            return Set((document.symbols?.exprs.values.filter { $0.kind == .function } ?? []).map(\.name))
        }
        XCTAssertEqual(try functions("Row()"), ["thrice"])
        XCTAssertEqual(try functions("Text(\"\\(total(2))\")"), ["thrice", "total"])
        XCTAssertEqual(try functions("Other()"), ["unused"])
        XCTAssertEqual(try functions("Plain(title: \"total thrice\")"), ["thrice", "total"])
        XCTAssertEqual(try functions("Plain(title: \"a\")"), [])
        let appended = try LoomCompiler.PreparedPrelude(bundle.text).appending("component Plain(title) { Text(\"\\(total(1))\") }")
        let document = try LoomCompiler.compile("Plain(title: \"a\")", prelude: appended)
        XCTAssertEqual(LoomTestPage(document: document).root.style.text, "4")
    }

    func testTheLastDefinitionOfAFuncIsTheOneReached() throws {
        let bundle = LoomPreludeBundle(core: "func tone(x) = low(x)\nfunc low(x) = x + 1\nfunc high(x) = x + 100", families: [
            .init(name: "loud", text: "component Loud() { Text(\"loud\") }\nfunc tone(x) = high(x)"),
        ])
        func shown(_ source: String, _ prelude: LoomCompiler.PreparedPrelude) throws -> (text: String?, functions: Set<String>) {
            let document = try LoomCompiler.compile(source, prelude: prelude)
            return (LoomTestPage(document: document).root.style.text, Set((document.symbols?.exprs.values.filter { $0.kind == .function } ?? []).map(\.name)))
        }
        let prepared = try LoomCompiler.PreparedPrelude(bundle.text)
        let families = try shown("Text(\"\\(tone(1))\")", prepared)
        XCTAssertEqual(families.text, "101")
        XCTAssertEqual(families.functions, ["tone", "high"])
        let appended = try shown("Text(\"\\(tone(1))\")", prepared.appending("func tone(x) = low(x) * 10"))
        XCTAssertEqual(appended.text, "20")
        XCTAssertEqual(appended.functions, ["tone", "low"])
    }
}
