import Foundation
@testable import LoomUI
import XCTest

final class WritingDirectionTests: XCTestCase {
    private var probes: [String] = []

    private func firstStrongIsRightToLeft(_ text: String) -> Bool {
        probes.append(text)
        for scalar in text.unicodeScalars {
            if LoomBidiLine.isRightToLeft(scalar) { return true }
            if scalar.properties.isAlphabetic { return false }
        }
        return false
    }

    private func resolves(_ text: String) -> Bool {
        probes = []
        return LoomWritingDirection.resolvesRightToLeft(text, trailingSpaceIsRightToLeft: firstStrongIsRightToLeft)
    }

    func testAShortParagraphIsAskedForAsAWhole() {
        XCTAssertFalse(resolves(""))
        XCTAssertEqual(probes, [])
        XCTAssertTrue(resolves("שלום hello"))
        XCTAssertEqual(probes, ["שלום hello"])
        XCTAssertFalse(resolves("hello שלום"))
        XCTAssertEqual(probes.count, 1)
    }

    func testALongParagraphIsDecidedByTheFirstPrefixWithAStrongLetter() {
        XCTAssertFalse(resolves("abc " + String(repeating: "שלום ", count: 5000)))
        XCTAssertEqual(probes.map(\.utf16.count), [64, 65])
        XCTAssertTrue(resolves("שלום " + String(repeating: "abc ", count: 5000)))
        XCTAssertEqual(probes.map(\.utf16.count), [64])
        XCTAssertTrue(resolves(String(repeating: "1 ", count: 80) + "שלום abc" + String(repeating: " abc", count: 5000)))
        XCTAssertEqual(probes.map(\.utf16.count), [64, 65, 128, 129, 256])
    }

    func testAParagraphWithAnIsolateIsNotCut() {
        let text = "\u{2067}שלום\u{2069} " + String(repeating: "hello ", count: 100)
        _ = resolves(text)
        XCTAssertEqual(probes, [text])
    }

    func testAPrefixNeverSplitsACharacter() {
        _ = resolves(String(repeating: "1", count: 63) + "👩‍👩‍👧 " + String(repeating: "a", count: 100))
        XCTAssertEqual(probes.first?.last, "👩‍👩‍👧")
    }

    func testParagraphContentsLeaveOutTheLineEnd() {
        let text = "ab\ncd\r\n\nef" as NSString
        func contents(_ index: Int) -> NSRange? { LoomWritingDirection.paragraphContents(text, at: index) }
        XCTAssertEqual(contents(0), NSRange(location: 0, length: 2))
        XCTAssertEqual(contents(2), NSRange(location: 0, length: 2))
        XCTAssertEqual(contents(3), NSRange(location: 3, length: 2))
        XCTAssertEqual(contents(7), NSRange(location: 7, length: 0))
        XCTAssertEqual(contents(10), NSRange(location: 8, length: 2))
        XCTAssertNil(contents(-1))
        XCTAssertNil(contents(11))
        XCTAssertNil(LoomWritingDirection.paragraphContents("ab\n", at: 3))
        XCTAssertNil(LoomWritingDirection.paragraphContents("", at: 0))
    }

    func testAnArrowLeavesASelectionAtTheEdgeItPointsTo() {
        let selection = NSRange(location: 3, length: 4)
        XCTAssertEqual(LoomWritingDirection.edge(of: selection, right: true, rightToLeft: false), 7)
        XCTAssertEqual(LoomWritingDirection.edge(of: selection, right: false, rightToLeft: false), 3)
        XCTAssertEqual(LoomWritingDirection.edge(of: selection, right: true, rightToLeft: true), 3)
        XCTAssertEqual(LoomWritingDirection.edge(of: selection, right: false, rightToLeft: true), 7)
    }

    func testTheCaretOfAnEmptyLineStandsAtItsEdge() {
        func x(_ edge: LoomEmptyLine.Edge, width: CGFloat = 100) -> CGFloat {
            LoomEmptyLine(edge: edge, indent: 12, padding: 5, width: width).caretX(caretWidth: 2)
        }
        XCTAssertEqual(x(.left), 17)
        XCTAssertEqual(x(.right), 93)
        XCTAssertEqual(x(.center), 49)
        XCTAssertEqual(x(.right, width: 0), 5)
        XCTAssertEqual(x(.center, width: 0), 5)
    }
}
