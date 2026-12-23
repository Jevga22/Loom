import Foundation
import XCTest
@testable import LoomUI

final class InlineAttachmentTests: XCTestCase {
    func testTheBoxHangsBelowTheBaselineByItsOffset() {
        let box = InlineAttachmentBox(size: CGSize(width: 20, height: 16), baselineOffset: 3)
        XCTAssertEqual(box.bounds, CGRect(x: 0, y: -3, width: 20, height: 16))
        XCTAssertEqual(box.baseline, CGPoint(x: 0, y: -3))
    }

    func testTheFrameEndsWhereTheGlyphSits() {
        let box = InlineAttachmentBox(size: CGSize(width: 20, height: 16), baselineOffset: 0)
        let frame = box.frame(line: CGRect(x: 5, y: 40, width: 200, height: 18), glyph: CGPoint(x: 30, y: 15), inset: 4, top: 2)
        XCTAssertEqual(frame, CGRect(x: 39, y: 41, width: 20, height: 16))
    }

    func testAttachmentsBecomeTheirTextInAPartOfTheString() {
        let text = "Hi \u{FFFC} and \u{FFFC}\u{FFFC}!"
        let runs = [InlineAttachmentRun(range: NSRange(location: 3, length: 1), text: "🐶"), InlineAttachmentRun(range: NSRange(location: 9, length: 2), text: ":)")]
        XCTAssertEqual(InlineAttachmentRun.plain(text, in: NSRange(location: 0, length: 12), runs), "Hi 🐶 and :):)!")
        XCTAssertEqual(InlineAttachmentRun.plain(text, in: NSRange(location: 3, length: 5), [runs[0]]), "🐶 and")
        XCTAssertEqual(InlineAttachmentRun.plain(text, in: NSRange(location: 0, length: 2), []), "Hi")
    }
}
