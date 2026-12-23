import CLoomHost
import LoomCore
import XCTest
@testable import LoomDesktop

func prepareDesktopText() {
    let image = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".png")
    defer { try? FileManager.default.removeItem(at: image) }
    XCTAssertTrue(loom_host_capture(image.path, 16, 16, 1, { _, _, _, _ in }, { _, _, _, _, _, _ in },
                                   { _, _, _, _, _ in }, { _, _, _ in }, { _ in false }))
}

final class TypesetterTests: XCTestCase {
    private let face = Face(family: Palette.system, size: 14, weight: 400)
    private var type: Typesetter!

    override func setUpWithError() throws {
        prepareDesktopText()
        type = try Typesetter(palette: Palette(file: nil, name: "light"), images: Images(icons: nil, media: nil))
    }

    private func block(_ text: String, width: Double = .infinity, limit: Int = 0, _ truncation: Typesetter.Truncation = .end, editing: Bool = false) -> TextBlock {
        type.block(.init(spans: [Span(text: text, face: face)], width: width, limit: limit, truncation: truncation, editing: editing))
    }

    private func lines(_ block: TextBlock, _ text: String) -> [String] {
        let bytes = Array(text.utf8)
        return (0..<block.lines).map { String(decoding: bytes[block.start($0)..<block.end($0)], as: UTF8.self) }
    }

    func testPaintedLinesAreAsWideAsTheLayoutSays() {
        let bold = Face(family: Palette.system, size: 14, weight: 700)
        for text in ["Plain text that wraps onto a second and a third line", "שלום עולם, one two (12:45) مرحبا بالعالم", "Résumé 👩‍👩‍👧 and 👋🏽 日本語のテキスト"] {
            for width in stride(from: 60.0, through: 300, by: 20) {
                let cut = text.index(text.startIndex, offsetBy: 12)
                let spans = [Span(text: String(text[..<cut]), face: face), Span(text: String(text[cut...]), face: bold, ink: Ink(1, 0, 0), kern: 0.5)]
                let made = type.block(.init(spans: spans, width: width))
                XCTAssertEqual(made.start(0), 0)
                XCTAssertEqual(made.end(made.lines - 1), text.utf8.count)
                for line in 1..<max(1, made.lines) { XCTAssertEqual(made.start(line), made.end(line - 1), text) }
                XCTAssertEqual(made.widths.max()!, Double(made.size.width), accuracy: 1.5, "\(text) \(width)")
                XCTAssertLessThanOrEqual(made.widths.max()!, width + 0.5, "\(text) \(width)")
            }
        }
    }

    func testBreakingInsideAWordFitsTheGlyphsOnEachLine() {
        let face = Face(family: Palette.system, size: 28, weight: 400)
        for (text, width) in [("المحادثات", 78.0), ("التحديثات", 76.0), ("ToToToTo", 56.0)] {
            let made = type.block(.init(spans: [Span(text: text, face: face)], width: width))
            XCTAssertEqual(lines(made, text).joined(), text)
            XCTAssertLessThanOrEqual(made.widths.max()!, width + 0.5, text)
            XCTAssertEqual(made.widths.max()!, Double(made.size.width), accuracy: 1, text)
        }
    }

    func testLinesEndBeforeTheNewlineAndOnlyFieldsKeepAnEmptyLastOne() {
        let text = "é one\n\ntwo\n"
        XCTAssertEqual(lines(block(text), text), ["é one", "", "two"])
        XCTAssertEqual(lines(block(text, editing: true), text), ["é one", "", "two", ""])
        XCTAssertEqual(block(text, editing: true).size.height, block(text).size.height / 3 * 4)
        XCTAssertEqual(lines(block("\n", editing: true), "\n"), ["", ""])
        XCTAssertEqual(block("a\0b").end(0), 3)
    }

    func testAZeroWidthLabelDoesNotSplitComposedCharacters() {
        let text = "A👨🏽‍💻e\u{301}🇬🇧B"
        let collapsed = block(text, width: 0)
        XCTAssertEqual(lines(collapsed, text), text.map(String.init))
        XCTAssertEqual(collapsed.size.height, block(text, width: 1).size.height)
        let clipped = block(text, width: 0, limit: 2, .clip)
        XCTAssertEqual(clipped.end(1), "A👨🏽‍💻".utf8.count)
    }

    func testALimitedTextIsShortenedWhereItsStyleAsks() {
        let text = "one two three four five six seven"
        let whole = block(text), width = whole.widths[0] / 2
        for truncation in [Typesetter.Truncation.end, .middle, .start] {
            let made = block(text, width: width, limit: 1, truncation)
            XCTAssertTrue(made.truncated)
            XCTAssertEqual(made.lines, 1)
            XCTAssertLessThanOrEqual(made.widths[0], width + 0.5)
            XCTAssertGreaterThan(made.widths[0], width * 0.7)
            let isTailShown = made.x(0, text.utf8.count - 1) < made.widths[0] - 1
            XCTAssertEqual(isTailShown, truncation != .end, "\(truncation)")
        }
        XCTAssertEqual(block(text, width: width, .middle).lines, 1)
        XCTAssertGreaterThan(block(text, width: width, .end).lines, 1)
        let clipped = block(text, width: width, limit: 1, .clip)
        XCTAssertTrue(clipped.truncated)
        XCTAssertLessThan(clipped.end(0), text.utf8.count)
        XCTAssertTrue(block("one\ntwo", width: 300, limit: 1).truncated)
        XCTAssertGreaterThan(block("one\ntwo", width: 300, limit: 1).widths[0], block("one").widths[0])
    }

    func testLinesJoinedInOneRowAreMeasuredAsTheyAreDrawn() {
        let text = "Mara\n\nTy\noffice"
        for truncation in [Typesetter.Truncation.middle, .start] {
            let whole = block(text, truncation)
            XCTAssertEqual(whole.lines, 1)
            XCTAssertEqual(whole.widths[0], Double(whole.size.width), accuracy: 1, "\(truncation)")
            for width in stride(from: whole.widths[0] - 8, to: whole.widths[0], by: 1) {
                let made = block(text, width: width, truncation)
                XCTAssertLessThanOrEqual(made.widths[0], width + 0.5, "\(truncation) \(width)")
            }
        }
    }

    func testBalancedLinesAreCloserInWidth() {
        let text = "Balanced titles do not leave one word alone"
        let width = block(text).widths[0] * 0.8
        let plain = block(text, width: width), balanced = block(text, width: width, .balance)
        XCTAssertEqual(plain.lines, 2)
        XCTAssertEqual(balanced.lines, 2)
        XCTAssertLessThan(abs(balanced.widths[0] - balanced.widths[1]), abs(plain.widths[0] - plain.widths[1]))
    }

    func testTheElementsOwnFontSetsTheLineHeight() {
        let small = Face(family: Palette.system, size: 10, weight: 400)
        let spans = [Span(text: "small", face: small), Span(text: " large", face: face)]
        let own = type.block(.init(spans: spans, width: .infinity, base: face)), first = type.block(.init(spans: spans, width: .infinity))
        XCTAssertEqual(own.height, block("x").height)
        XCTAssertLessThan(first.height, own.height)
        let fixed = type.block(.init(spans: spans, width: .infinity, lineHeight: 30))
        XCTAssertEqual(fixed.size.height, 30)
    }

    func testShapingIsSharedBetweenColorsAndForgetsOldText() {
        let shaper = HostTextShaper(), style = shaper.style(face)
        let first = shaper.clusters(of: "shared text\nsecond", style: style)
        XCTAssertEqual(first.map { $0.range.length }.reduce(0, +), 18)
        for index in 0..<(HostTextShaper.capacity * 2) { _ = shaper.clusters(of: "\(index)", style: style) }
        XCTAssertEqual(shaper.clusters(of: "shared text\nsecond", style: style), first)
        XCTAssertEqual(shaper.lineBreaks(in: "a b\nc"), [2, 4, 5])
    }

    func testALongTextThatKeepsChangingLeavesFewOldCopies() {
        let long = String(repeating: "line\n", count: 40), shown = block(long), title = block("title")
        XCTAssertGreaterThan(shown.lines, 24)
        for step in 1...300 {
            type.sweep()
            type.keep(shown)
            _ = block(long + "\(step)")
            XCTAssertLessThanOrEqual(type.blocks.count, 18)
            if step < 128 { XCTAssertTrue(type.blocks.values.contains { $0 === title }) }
        }
        XCTAssertFalse(type.blocks.values.contains { $0 === title })
        XCTAssertTrue(block(long) === shown)
    }
}
