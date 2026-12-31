import LoomCore
import XCTest
@testable import LoomUI

final class TextEditorTypesetterEditTests: XCTestCase {
    private typealias Sample = TextEditorSample

    func testEveryChangeIsReportedAfterTheText() {
        let laid = TextEditorLines(width: 200)
        var edits: [String] = []
        laid.onEdit = { [unowned laid] range, delta, characters, attributes in
            edits.append("\(range.location)+\(range.length) \(delta) \(characters) \(attributes) \(laid.text.length)")
        }
        laid.setText(Sample.plain("abc"))
        laid.replace(NSRange(location: 1, length: 2), with: Sample.plain("שלום\n"))
        laid.replace(NSRange(location: 0, length: 1), with: NSAttributedString(string: ""))
        XCTAssertEqual(edits, ["0+3 3 true true 3", "1+5 3 true true 6", "0+0 -1 true true 5"])
        edits = []
        laid.alignParagraphs(around: NSRange(location: 0, length: 0), interfaceRightToLeft: false)
        laid.alignParagraphs(around: NSRange(location: 0, length: 0), interfaceRightToLeft: false)
        XCTAssertEqual(edits, ["0+5 0 false true 5"])
        XCTAssertEqual(laid.rows.first?.used.maxX ?? 0, 200, accuracy: 0.01)
        laid.setText(Sample.plain("abc\n"))
        laid.alignParagraphs(around: NSRange(location: 0, length: 0), interfaceRightToLeft: true)
        edits = []
        laid.alignParagraphs(around: NSRange(location: 4, length: 0), interfaceRightToLeft: false)
        XCTAssertEqual(edits, [])
    }

    func testNumbersWithoutAnEndKeepTheText() {
        let laid = TextEditorLines(Sample.plain("one two"), width: .infinity)
        XCTAssertEqual(laid.rows.map(\.row), [NSRange(location: 0, length: 7)])
        let loose = NSMutableAttributedString(attributedString: Sample.plain("three "))
        for value in [Double.nan, .infinity, -.infinity] {
            loose.addAttribute(.kern, value: value, range: NSRange(location: 0, length: 6))
            laid.replace(NSRange(location: 0, length: 0), with: loose)
            _ = laid.used
            laid.replace(NSRange(location: 0, length: 6), with: Sample.plain("four "))
            let fresh = TextEditorLines(NSAttributedString(attributedString: laid.text), width: TextEditorLines.unlimited)
            XCTAssertEqual(laid.used, fresh.used)
            XCTAssertEqual(laid.caret(at: laid.text.length), fresh.caret(at: fresh.text.length))
        }
    }

    #if LOOM_PORTABLE
    func testMarkedTextIsUnderlinedInTheVisibleLines() throws {
        let laid = TextEditorLines(Sample.plain("abc\ndef\nghi"), width: 200), rows = laid.rows
        laid.underline(NSRange(location: 1, length: 4), .marked)
        laid.underline(NSRange(location: 5, length: 1), .clause)
        let area = rows[1].line.insetBy(dx: 0, dy: 1)
        let drawing = try XCTUnwrap(laid.drawing(in: area, scale: 2)?.editor)
        XCTAssertIdentical(drawing.retained, laid.editor)
        XCTAssertEqual(drawing.area, area)
        XCTAssertEqual(drawing.scale, 2)
        XCTAssertEqual(laid.underlines.map(\.range), [NSRange(location: 1, length: 4), NSRange(location: 5, length: 1)])
        XCTAssertEqual(laid.underlines.map(\.value), [.marked, .clause])
        laid.clearUnderlines()
        XCTAssertNotNil(laid.drawing(in: rows[1].line, scale: 2)?.editor)
        XCTAssertTrue(laid.underlines.isEmpty)
        XCTAssertNil(laid.drawing(in: CGRect(x: 0, y: 900, width: 10, height: 10), scale: 2))
    }
    #endif

    func testChangesBetweenTwoQuestionsReachRustAsOne() {
        for seed in 0..<12 {
            var random = Sample.Random(state: UInt64(seed + 1) &* 7919)
            let laid = TextEditorLines(Sample.random(&random, words: 30), width: [40, 120, 300][seed % 3])
            for step in 0..<12 {
                _ = laid.used
                for _ in 0...step % 4 {
                    let start = Int.random(in: 0...laid.text.length, using: &random), length = Int.random(in: 0...min(9, laid.text.length - start), using: &random)
                    laid.replace(NSRange(location: start, length: length), with: Sample.random(&random, words: step % 3))
                    if step % 5 == 0, laid.text.length > 4 { laid.storage.addAttribute(.font, value: LoomFont.boldSystemFont(ofSize: 21), range: NSRange(location: 1, length: 3)) }
                }
                let fresh = TextEditorLines(NSAttributedString(attributedString: laid.text), width: laid.width), note = "seed \(seed) step \(step)"
                XCTAssertEqual(laid.rows.map(\.row), fresh.rows.map(\.row), note)
                XCTAssertEqual(laid.rows.map(\.line), fresh.rows.map(\.line), note)
                XCTAssertEqual(laid.rows.map(\.bounds), fresh.rows.map(\.bounds), note)
                XCTAssertEqual(laid.used, fresh.used, note)
            }
        }
    }

    #if LOOM_PORTABLE
    func testADrawingKeepsTheColorsOfTheText() throws {
        let red = LoomColor(red: 1, green: 0, blue: 0, alpha: 1), blue = LoomColor(red: 0, green: 0, blue: 1, alpha: 1)
        let laid = TextEditorLines(Sample.plain("abcd"), width: 200)
        func inks() throws -> [(NSRange, [Double])] {
            var reader = try XCTUnwrap(laid.frames(laid.whole, picture: (laid.used, 1, nil)).picture)
            return try XCTUnwrap(reader.items(minimum: 40) { reader in
                guard let range = reader.range(), let r = reader.double(), let g = reader.double(), let b = reader.double(), let a = reader.double() else { return nil }
                return (range, [r, g, b, a])
            })
        }
        laid.storage.addAttribute(.foregroundColor, value: red, range: NSRange(location: 0, length: 3))
        laid.setInk(blue, in: NSRange(location: 1, length: 1))
        XCTAssertNotNil(laid.drawing(in: laid.used, scale: 1)?.editor)
        let painted = try inks(), expected = try XCTUnwrap(blue.srgbComponents)
        XCTAssertEqual(painted.map(\.0), [NSRange(location: 1, length: 1)])
        XCTAssertEqual(painted.map(\.1), [[expected[0], expected[1], expected[2], expected[3]]])
        laid.setInk(nil, in: NSRange(location: 0, length: 4))
        XCTAssertNotNil(laid.drawing(in: laid.used, scale: 1)?.editor)
        XCTAssertTrue(try inks().isEmpty)
    }
    #endif
}
