@testable import LoomCompiler
@testable import LoomCore
import XCTest

final class TextDirectionTests: XCTestCase {
    private func rightToLeft(_ text: String) throws -> Bool? {
        let document = try LoomCompiler.compile("import text\nstate label = \"\"\nVStack { Text(label).id(\"label\").disabled(text.rightToLeft(label)) }", libraries: .standard)
        let runtime = LoomRuntime(document: document, initialState: ["label": .string(text)], libraries: .standard, trust: .app)
        var found: Bool?
        runtime.root.forEachDescendant { if $0.style.id == "label" { found = $0.style.disabled } }
        return found
    }

    func testLabelsOfOneScriptHaveItsDirection() throws {
        for text in ["\u{05E2}\u{05D5}\u{05D3}", "\u{0627}\u{0644}\u{0645}\u{0632}\u{064A}\u{062F}", "\u{0645}\u{06CC}\u{200C}\u{062E}\u{0648}\u{0627}\u{0647}\u{0645}", "\u{0710}\u{0712}", "\u{10D00}\u{10D01}"] {
            XCTAssertEqual(try rightToLeft(text), true, text)
        }
        for text in ["", "more", "\u{0435}\u{0449}\u{0451}", "\u{66F4}\u{591A}", "\u{0E40}\u{0E1E}\u{0E34}\u{0E48}\u{0E21}", "12:45", "...", "\u{1F600}"] {
            XCTAssertEqual(try rightToLeft(text), false, text)
        }
    }

    func testDigitsAndPunctuationBeforeTheFirstWordAreSkipped() throws {
        XCTAssertEqual(try rightToLeft("12 \u{05E2}\u{05D5}\u{05D3}"), true)
        XCTAssertEqual(try rightToLeft("(\u{0627}\u{0644}\u{0645}\u{0632}\u{064A}\u{062F})"), true)
        XCTAssertEqual(try rightToLeft("12 more"), false)
    }

    func testTheFirstLetterOrMarkDecides() {
        XCTAssertTrue(LoomTextDirection.isRightToLeft("\u{05D0} more"))
        XCTAssertFalse(LoomTextDirection.isRightToLeft("more \u{05D0}"))
        XCTAssertTrue(LoomTextDirection.isRightToLeft("\u{200F}more"))
        XCTAssertFalse(LoomTextDirection.isRightToLeft("\u{200E}\u{05D0}"))
        XCTAssertFalse(LoomTextDirection.isRightToLeft("\u{0661}\u{0662} more"))
    }

    func testTextPastTheLimitIsLeftToRight() throws {
        XCTAssertEqual(try rightToLeft(String(repeating: "\u{05D0}", count: 4096)), true)
        XCTAssertEqual(try rightToLeft(String(repeating: "\u{05D0}", count: 4097)), false)
    }
}
