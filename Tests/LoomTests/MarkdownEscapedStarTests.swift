import XCTest
@testable import LoomCore

final class MarkdownEscapedStarTests: XCTestCase {
    func testEscapedStarsInALinkLabelStayText() {
        let parsed = LoomMarkdown.parse(#"🧮 [2\*\*3](power) is 8"#)
        XCTAssertEqual(parsed.string, "🧮 2**3 is 8")
        XCTAssertTrue(parsed.bold.isEmpty)
        XCTAssertEqual(parsed.links.map(\.range), [NSRange(location: 3, length: 4)])
        XCTAssertEqual(parsed.links.map(\.target), ["power"])
    }

    func testEscapedStarsMatchTheRichParser() {
        let source = #"[\*\*kwargs](python)"#
        let basic = LoomMarkdown.parse(source)
        let rich = LoomRichMarkdown.parse(source)
        XCTAssertEqual(basic.string, "**kwargs")
        XCTAssertEqual(basic.string, rich.string)
        XCTAssertEqual(basic.links.map(\.range), rich.links.map(\.range))
        XCTAssertTrue(basic.bold.isEmpty)
    }

    func testMarkersNextToEscapedStarsStillOpenAndCloseBold() {
        let parsed = LoomMarkdown.parse(#"**[é\] \*](x)** and **y**"#)
        XCTAssertEqual(parsed.string, "é] * and y")
        XCTAssertEqual(parsed.bold, [NSRange(location: 0, length: 4), NSRange(location: 9, length: 1)])
        XCTAssertEqual(parsed.links.map(\.range), [NSRange(location: 0, length: 4)])
    }

    func testAnEscapedStarDoesNotPairWithAStarOutsideTheLabel() {
        let parsed = LoomMarkdown.parse(#"[a\*](x)* b"#)
        XCTAssertEqual(parsed.string, "a** b")
        XCTAssertTrue(parsed.bold.isEmpty)
        XCTAssertEqual(parsed.links.map(\.range), [NSRange(location: 0, length: 2)])
    }

    func testAnEscapedBackslashLeavesTheMarkerActive() {
        let parsed = LoomMarkdown.parse(#"[a\\**b**](x)"#)
        XCTAssertEqual(parsed.string, #"a\b"#)
        XCTAssertEqual(parsed.bold, [NSRange(location: 2, length: 1)])
    }
}
