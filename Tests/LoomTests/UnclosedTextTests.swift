import LoomCore
import XCTest
@testable import LoomCompiler

final class UnclosedTextTests: XCTestCase {
    func testStringsThatSpanLinesStayValid() {
        XCTAssertEqual(diagnostic("Text(\"one\ntwo\")\nText(\"three\")"), "compiled")
        XCTAssertEqual(diagnostic("""
        Text("first line
        second line, it goes on
        and ends")
        VStack {
            Text("Hello)
            Text("World")
            Text("again").id("again")
        }
        """), "5:10: unterminated string")
        XCTAssertEqual(diagnostic("Text(\"one\ntwo\")\nText('three')"), "3:6: unexpected character '''")
    }

    func testACommentThatHidesTheRestIsReportedByTheCheck() throws {
        var warnings: [CompileError] = []
        _ = try LoomCompiler.compile("Text(\"One\")\n/* later\nText(\"Two\")", warnings: { warnings.append($0) })
        XCTAssertEqual(warnings.map(\.description), ["2:1: this /* has no */, so the rest of the document is a comment"])
        XCTAssertEqual(warnings.map(\.strict), [true])
        warnings = []
        _ = try LoomCompiler.compile("Text(\"One\") /* done */\n/* end **/", warnings: { warnings.append($0) })
        XCTAssertEqual(warnings.map(\.message), [])
    }
}
