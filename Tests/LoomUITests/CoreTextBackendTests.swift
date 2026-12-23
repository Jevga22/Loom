import AppKit
import CoreText
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class CoreTextBackendTests: XCTestCase {
    private let font = FontSpec(size: 13, weight: "regular")

    func testDocumentSpansKeepNativeDefaultsAndRunBoundaries() {
        typealias Label = LoomCoreTextBackend.Label
        var first = Label.Span("a", font: nil)
        first.identity = 1
        var second = first.replacingText("b")
        second.identity = 2
        var last = Label.Span("😎", font: .systemFont(ofSize: 16))
        last.underlineStyle = NSUnderlineStyle.double.rawValue
        last.strikeStyle = NSUnderlineStyle.thick.rawValue
        last.alignment = .right
        last.inkFromContext = true
        let label = Label(spans: [first, second, last], color: nil)
        XCTAssertNil(label.firstFont)
        XCTAssertNil(label.firstColor)
        XCTAssertEqual(CFArrayGetCount(CTLineGetGlyphRuns(label.line)), 3)
        let fields = label.bridged.attributes(at: 2, effectiveRange: nil)
        XCTAssertEqual(fields[.underlineStyle] as? Int, last.underlineStyle)
        XCTAssertEqual(fields[.strikethroughStyle] as? Int, last.strikeStyle)
        XCTAssertEqual((fields[.paragraphStyle] as? NSParagraphStyle)?.alignment, .right)
        XCTAssertEqual(fields[.init(kCTForegroundColorFromContextAttributeName as String)] as? Bool, true)
        XCTAssertEqual(CTTypesetterSuggestLineBreak(CTFramesetterGetTypesetter(label.framesetter), 0, 200), 4)
    }

    func testLabelFontAndColorRunsListPlainRunsAndRejectOtherAttributes() throws {
        let font = NSFont.systemFont(ofSize: 13)
        let bold = NSFont.boldSystemFont(ofSize: 13)
        let text = NSMutableAttributedString(string: "abc", attributes: [.font: font, .foregroundColor: NSColor.red])
        text.addAttribute(.font, value: bold, range: NSRange(location: 2, length: 1))
        let runs = try XCTUnwrap(LoomCoreTextBackend.Label(input: text).fontAndColorRuns)
        XCTAssertEqual(runs.map(\.font), [font, bold])
        XCTAssertEqual(runs.map(\.color), [.red, .red])
        XCTAssertEqual(LoomCoreTextBackend.Label.empty.fontAndColorRuns?.count, 0)
        XCTAssertNil(LoomCoreTextBackend.Label("x", font: font).fontAndColorRuns)
        text.addAttribute(.link, value: "https://telegram.org", range: NSRange(location: 0, length: 1))
        XCTAssertNil(LoomCoreTextBackend.Label(input: text).fontAndColorRuns)
    }

    func testLabelForegroundAtIndexReadsEachRunAndRejectsOutOfRange() {
        let text = NSMutableAttributedString(string: "ab", attributes: [.foregroundColor: NSColor.red])
        text.addAttribute(.foregroundColor, value: NSColor.blue, range: NSRange(location: 1, length: 1))
        let label = LoomCoreTextBackend.Label(input: text)
        XCTAssertEqual(label.foreground(at: 0), .red)
        XCTAssertEqual(label.foreground(at: 1), .blue)
        XCTAssertNil(label.foreground(at: 2))
        XCTAssertNil(label.foreground(at: -1))
        XCTAssertNil(LoomCoreTextBackend.Label("x", font: .systemFont(ofSize: 13)).foreground(at: 0))
    }

    func testLabelPreservesHostDecorations() throws {
        let label = LoomCoreTextBackend.Label("abc", font: .systemFont(ofSize: 13))
        let rect = CGRect(x: 1, y: 2, width: 8, height: 13)
        let range = NSRange(location: 0, length: 1)
        let host = try XCTUnwrap(label.hostLayout(lines: [label.line], origins: [.zero], size: label.size, lineHeight: 16,
                                                  paletteIdentity: 0, spoilers: [(range, rect)], spoilerColor: NSColor.gray.cgColor,
                                                  emojis: [(range, "123", rect)], lineFills: [[(rect, NSColor.red.cgColor)]]))
        XCTAssertEqual(host.lineFills.first?.first?.rect, rect)
        XCTAssertEqual(host.emojis.first?.id, "123")
        XCTAssertEqual(host.spoilers.first?.range, range)
    }

    func testDetachedMeasurementUsesContextStringsAndFonts() {
        var context = LoomUIContext(theme: .light, localize: { "translated " + $0 })
        context.format = { key, args in key + args[0].text }
        let environment = context.makeEnvironment()
        XCTAssertEqual(environment.localized("title"), "translated title")
        XCTAssertEqual(environment.formatted("name", [.string("Alice")]), "nameAlice")
        XCTAssertTrue(environment is LoomTextFontProvider)
        XCTAssertTrue(environment is LoomSpanTextLayout)
    }

    private func attributedShape(_ text: String, width: CGFloat, alignment: LoomTextAlignment = .natural, lineLimit: Int? = nil) -> LoomHostTextLayout? {
        let string = NSAttributedString(string: text, attributes: [.font: LoomTextMetrics.font(font)])
        return TextSystem.shapeAttributedText(string, maxWidth: width, alignment: alignment, lineLimit: lineLimit)
    }

    private func assertSameGeometry(_ a: LoomHostTextLayout?, _ b: LoomHostTextLayout?, file: StaticString = #filePath, line: UInt = #line) {
        guard let a, let b else { return XCTFail("missing layout", file: file, line: line) }
        XCTAssertEqual(a.size, b.size, file: file, line: line)
        XCTAssertEqual(a.lineHeight, b.lineHeight, file: file, line: line)
        XCTAssertEqual(a.origins, b.origins, file: file, line: line)
        XCTAssertEqual(a.lines.map { CTLineGetStringRange($0).location }, b.lines.map { CTLineGetStringRange($0).location }, file: file, line: line)
        XCTAssertEqual(a.lines.map { CTLineGetGlyphCount($0) }, b.lines.map { CTLineGetGlyphCount($0) }, file: file, line: line)
        XCTAssertEqual(a.string, b.string, file: file, line: line)
    }

    func testLineModesAndNativeStylesDoNotShareLayouts() throws {
        let backend = LoomCoreTextBackend()
        let native = NSFont.systemFont(ofSize: 13)
        var request = LoomTextRequest("First line\nSecond line with more text", font: font, maxWidth: 120, lineLimit: 1)
        let standard = try XCTUnwrap(backend.coreLayout(request, theme: .light))
        request.lineMode = .compact
        let compact = try XCTUnwrap(backend.coreLayout(request, theme: .light, nativeFont: native, nativeInk: .systemBlue))
        XCTAssertEqual(compact.host.lines.count, 1)
        XCTAssertTrue(compact.truncated)
        XCTAssertLessThanOrEqual(compact.lineGeometry[0].width, 120.5)
        XCTAssertTrue(backend.coreLayout(request, theme: .light, nativeFont: native, nativeInk: .systemBlue) === compact)
        XCTAssertFalse(backend.coreLayout(request, theme: .light, nativeFont: native, nativeInk: .red) === compact)
        XCTAssertFalse(backend.coreLayout(request, theme: .light, nativeFont: .boldSystemFont(ofSize: 13), nativeInk: .systemBlue) === compact)
        XCTAssertFalse(backend.coreLayout(request, theme: .light) === standard)
        request.lineMode = .textView
        let paragraph = try XCTUnwrap(backend.coreLayout(request, theme: .light, nativeFont: native, nativeInk: .systemBlue))
        XCTAssertFalse(paragraph === compact)
        var options = TextSystem.AttributedParagraphOptions()
        options.rules = .textView
        options.lineLimit = 1
        let reference = TextSystem.AttributedParagraph(try XCTUnwrap(compact.selectionText)).shape(width: 120, options: options)
        XCTAssertEqual(paragraph.size, reference.size)
        XCTAssertEqual(paragraph.host.origins, reference.glyphOrigins())
    }

    func testCompactKeepsFirstRunDirectionAndUnadjustedBaseline() throws {
        let backend = LoomCoreTextBackend()
        let native = try XCTUnwrap(NSFont(name: "Georgia", size: 14))
        for text in ["abc שלום", "שלום abc", "שלום", "a\tb  ", "🎨"] {
            var request = LoomTextRequest(text, font: font, maxWidth: 310)
            request.lineMode = .compact
            let layout = try XCTUnwrap(backend.coreLayout(request, theme: .light, nativeFont: native, nativeInk: .red))
            let height = floor(CTFontGetAscent(native) + CTFontGetDescent(native))
            let line = try XCTUnwrap(layout.host.lines.first)
            let first = try XCTUnwrap((CTLineGetGlyphRuns(line) as? [CTRun])?.first)
            let flush = CTRunGetStatus(first).contains(.rightToLeft) ? 1.0 : 0.0
            XCTAssertEqual(layout.host.origins.first?.x, CGFloat(CTLineGetPenOffsetForFlush(line, flush, layout.size.width)))
            XCTAssertEqual(layout.host.origins.first?.y, height - 2 * floor(height * 0.12))
            request.lineMode = .singleLine
            request.maxWidth = 2
            let narrow = try XCTUnwrap(backend.coreLayout(request, theme: .light))
            XCTAssertTrue(narrow.truncated)
            XCTAssertEqual(narrow.host.lines.count, 1)
        }
    }

    func testSingleLineFollowsTheBaselinePolicyOfPrepareSingleLine() throws {
        let backend = LoomCoreTextBackend()
        let native = try XCTUnwrap(NSFont(name: "Georgia", size: 14))
        for text in ["12:45", "Today", "שלום abc"] {
            let attributed = NSAttributedString(string: text, attributes: [.font: native, .foregroundColor: NSColor.red])
            let legacy = try XCTUnwrap(TextSystem.prepareSingleLine(attributed, maxWidth: 400, centered: false))
            var request = LoomTextRequest(text, font: font, maxWidth: 400, lineLimit: 1, alignment: .leading)
            request.lineMode = .singleLine
            let lifted = try XCTUnwrap(backend.coreLayout(request, theme: .light, nativeFont: native, nativeInk: .red))
            XCTAssertEqual(lifted.host.origins, legacy.origins)
            XCTAssertEqual(lifted.size, legacy.size)
            request.alignsToSystemBaseline = false
            let unlifted = try XCTUnwrap(backend.coreLayout(request, theme: .light, nativeFont: native, nativeInk: .red))
            let height = floor(CTFontGetAscent(native) + CTFontGetDescent(native))
            XCTAssertEqual(unlifted.host.origins.first?.y, height - 2 * floor(height * 0.12))
        }
    }

    func testPlainSpansLayOutAsTheAttributedStringTheyReplace() {
        let backend = LoomCoreTextBackend()
        for text in ["Hello", "A longer caption that wraps across several lines of the row", "כותרת ארוכה מאוד שנשברת לשורות", "🤡 General 東京 News   "] {
            for width: CGFloat in [40, 120, 400] {
                for limit in [0, 1, 2] {
                    for alignment in [LoomTextAlignment.natural, .center, .trailing, .naturalTrailing] {
                        let request = LoomTextRequest(text, font: font, maxWidth: width, lineLimit: limit, alignment: alignment)
                        let layout = backend.coreLayout(request, theme: .light)
                        assertSameGeometry(layout?.host, attributedShape(text, width: width, alignment: alignment, lineLimit: limit == 0 ? nil : limit))
                    }
                }
            }
        }
    }

    func testRichSpansKeepFontsLinksAndEmojiPlacement() throws {
        var bold = LoomRun(location: 0, length: 4)
        bold.weight = "semibold"
        var link = LoomRun(location: 5, length: 4)
        link.link = "https://telegram.org"
        var emoji = LoomRun(location: 10, length: 2)
        emoji.emoji = "5368324170671202286"
        let rich = LoomRichText(string: "Bold link 🙂 tail", runs: [bold, LoomRun(location: 4, length: 1), link, LoomRun(location: 9, length: 1), emoji, LoomRun(location: 12, length: 5)])
        let backend = LoomCoreTextBackend()
        let layout = try XCTUnwrap(backend.coreLayout(LoomTextRequest(rich, font: font, maxWidth: 300), theme: .light))
        let attributed = try XCTUnwrap(LoomSpanShaper.attributed(rich, font: font, color: nil, theme: .light, resolvesInk: true))
        let expected = TextSystem.shapeAttributedText(attributed.text, maxWidth: 300, alignment: .natural)
        assertSameGeometry(layout.host, expected)
        XCTAssertEqual(layout.host.links.map(\.target), ["https://telegram.org"])
        XCTAssertEqual(layout.host.links.map(\.range), [NSRange(location: 5, length: 4)])
        XCTAssertEqual(layout.host.emojis.map(\.id), ["5368324170671202286"])
        XCTAssertEqual(layout.host.emojis.first?.rect, expected?.embeddedRect(for: NSRange(location: 10, length: 2)))
        let runFonts = (CTLineGetGlyphRuns(layout.host.lines[0]) as! [CTRun]).compactMap { (CTRunGetAttributes($0) as NSDictionary)[NSAttributedString.Key.font] as? NSFont }
        XCTAssertTrue(runFonts.contains { $0.fontDescriptor.symbolicTraits.contains(.bold) })
    }

    func testEqualSpansShareOneCachedLayout() {
        let backend = LoomCoreTextBackend()
        var run = LoomRun(location: 0, length: 5)
        run.italic = true
        let first = backend.coreLayout(LoomTextRequest(LoomRichText(string: "Hello world", runs: [run, LoomRun(location: 5, length: 6)]), font: font, maxWidth: 200), theme: .light)
        let second = backend.coreLayout(LoomTextRequest(LoomRichText(string: "Hello world", runs: [run, LoomRun(location: 5, length: 6)]), font: font, maxWidth: 200), theme: .light)
        XCTAssertNotNil(first)
        XCTAssertTrue(first === second)
        XCTAssertEqual(backend.shapedCount, 1)
        let narrower = backend.coreLayout(LoomTextRequest(LoomRichText(string: "Hello world", runs: [run, LoomRun(location: 5, length: 6)]), font: font, maxWidth: 30), theme: .light)
        XCTAssertFalse(first === narrower)
        let night = backend.coreLayout(LoomTextRequest("Hello world", font: font, maxWidth: 200), theme: .dark)
        let day = backend.coreLayout(LoomTextRequest("Hello world", font: font, maxWidth: 200), theme: .light)
        XCTAssertFalse(night === day)
        XCTAssertEqual(backend.shapedCount, 4)
    }

    func testCanonicalEquivalencePreservesUTF16Positions() throws {
        let backend = LoomCoreTextBackend()
        let a = try XCTUnwrap(backend.coreLayout(LoomTextRequest("é", font: font), theme: .light))
        let b = try XCTUnwrap(backend.coreLayout(LoomTextRequest("e\u{301}", font: font), theme: .light))
        XCTAssertEqual(a.lineGeometry.first?.range.length, 1)
        XCTAssertEqual(b.lineGeometry.first?.range.length, 2)
        XCTAssertNil(a.offset(ofCharacter: -1))
        XCTAssertNil(a.offset(ofCharacter: 2))
        XCTAssertNotNil(b.offset(ofCharacter: 2))
    }

    func testBaselinePolicyParticipatesInCacheIdentity() throws {
        let backend = LoomCoreTextBackend()
        var request = LoomTextRequest("Body", font: FontSpec(size: 15))
        let aligned = try XCTUnwrap(backend.coreLayout(request, theme: .light))
        request.alignsToSystemBaseline = false
        let native = try XCTUnwrap(backend.coreLayout(request, theme: .light))
        XCTAssertFalse(aligned === native)
        XCTAssertEqual(native.lineGeometry.first?.origin.y, native.lineHeight - 2 * floor(native.lineHeight * 0.12))
    }

    func testWrappingBeforeTruncationPreservesLineLimitAndGlyphCount() throws {
        let backend = LoomCoreTextBackend()
        var request = LoomTextRequest("A", font: FontSpec(size: 13), maxWidth: 155, lineLimit: 2)
        request.wrapsBeforeTruncating = true
        let short = try XCTUnwrap(backend.coreLayout(request, theme: .light))
        XCTAssertEqual(short.lineGeometry.first?.glyphCount, 1)
        XCTAssertFalse(short.truncated)
        request.text = LoomParsedSpans(plain: String(repeating: "Read more about this story. ", count: 10))
        let long = try XCTUnwrap(backend.coreLayout(request, theme: .light))
        XCTAssertEqual(long.lineGeometry.count, 2)
        XCTAssertTrue(long.truncated)
        XCTAssertLessThanOrEqual(long.size.width, request.maxWidth)
        request.wrapsBeforeTruncating = false
        XCTAssertFalse(long === backend.coreLayout(request, theme: .light))
    }

    func testDisabledCacheRetainsNoLayouts() {
        let backend = LoomCoreTextBackend(layoutLimit: 0)
        XCTAssertNotNil(backend.coreLayout(LoomTextRequest("Hello", font: font), theme: .light))
        XCTAssertEqual(backend.cachedLayouts, 0)
    }

    func testCacheStaysBounded() {
        let backend = LoomCoreTextBackend(layoutLimit: 4, costLimit: .max, widthLimit: 4)
        for index in 0 ..< 40 {
            XCTAssertNotNil(backend.coreLayout(LoomTextRequest("Row \(index)", font: font, maxWidth: 200), theme: .light))
            _ = backend.width("Row \(index)", font: font, trailingWhitespace: true, palette: LoomTheme.light)
        }
        XCTAssertLessThanOrEqual(backend.cachedLayouts, 8)
        XCTAssertNotNil(backend.coreLayout(LoomTextRequest("Row 39", font: font, maxWidth: 200), theme: .light))
        XCTAssertEqual(backend.shapedCount, 40)
        let small = LoomCoreTextBackend(layoutLimit: 1000, costLimit: 1, widthLimit: 4)
        for index in 0 ..< 10 { _ = small.coreLayout(LoomTextRequest("Row \(index)", font: font, maxWidth: 200), theme: .light) }
        XCTAssertLessThanOrEqual(small.cachedLayouts, 2)
    }

    func testTruncationGeometryAndHitTesting() throws {
        let backend = LoomCoreTextBackend()
        let text = "A caption that is much too long for its row"
        let layout = try XCTUnwrap(backend.coreLayout(LoomTextRequest(text, font: font, maxWidth: 80, lineLimit: 1), theme: .light))
        XCTAssertTrue(layout.truncated)
        XCTAssertEqual(layout.lineGeometry.count, 1)
        XCTAssertLessThanOrEqual(layout.lineGeometry[0].width, 80)
        XCTAssertFalse(layout.lineGeometry[0].rightToLeft)
        XCTAssertEqual(layout.characterIndex(at: CGPoint(x: -5, y: 0)), 0)
        XCTAssertEqual(layout.offset(ofCharacter: 0)?.x, layout.lineGeometry[0].origin.x)

        let wrapped = try XCTUnwrap(backend.coreLayout(LoomTextRequest(text, font: font, maxWidth: 80), theme: .light))
        XCTAssertFalse(wrapped.truncated)
        XCTAssertGreaterThan(wrapped.lineGeometry.count, 2)
        let second = wrapped.lineGeometry[1]
        XCTAssertEqual(wrapped.offset(ofCharacter: second.range.location), second.origin)
        XCTAssertEqual(wrapped.characterIndex(at: CGPoint(x: 0, y: second.origin.y)), second.range.location)
        XCTAssertEqual(wrapped.lineGeometry.map(\.range.length).reduce(0, +), (text as NSString).length)

        let rtl = try XCTUnwrap(backend.coreLayout(LoomTextRequest("כותרת", font: font, maxWidth: 200), theme: .light))
        XCTAssertTrue(rtl.lineGeometry[0].rightToLeft)
    }

    func testDrawingPaintsTheLines() throws {
        let layout = try XCTUnwrap(LoomCoreTextBackend().coreLayout(LoomTextRequest("Ink", font: font, color: .rgba(0x000000ff), maxWidth: 100), theme: .light))
        let context = try XCTUnwrap(CGContext(data: nil, width: 40, height: 20, bitsPerComponent: 8, bytesPerRow: 0,
                                              space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        layout.draw(in: context, at: CGPoint(x: 0, y: 4))
        let image = try XCTUnwrap(context.makeImage())
        let pixels = try XCTUnwrap(image.dataProvider?.data) as Data
        XCTAssertTrue(pixels.contains { $0 != 0 })
    }

    func testHostSizeAndWidthMatchCoreText() {
        for text in ["Badge", "12 345", "Night mode  "] {
            let attributed = NSAttributedString(string: text, attributes: [.font: LoomTextMetrics.font(font)])
            let line = CTLineCreateWithAttributedString(attributed)
            XCTAssertEqual(LoomTextMetrics.width(text, font: font), CGFloat(CTLineGetTypographicBounds(line, nil, nil, nil)))
            XCTAssertEqual(LoomTextMetrics.width(text, font: font, trailingWhitespace: false),
                           CGFloat(CTLineGetTypographicBounds(line, nil, nil, nil) - CTLineGetTrailingWhitespaceWidth(line)))
            XCTAssertEqual(LoomTextMetrics.hostSize(text, font: font, maxWidth: 60, lineLimit: 2),
                           TextSystem.shapeAttributedText(attributed, maxWidth: 60, alignment: .natural, lineLimit: 2)?.size)
        }
    }

    func testNativeFacesStyleRunsWithTheHostFontsAndInks() throws {
        let backend = LoomCoreTextBackend()
        let base = NSFont.systemFont(ofSize: 13)
        let faces = LoomCoreTextBackend.NativeFaces(bold: .boldSystemFont(ofSize: 13), italic: NSFont(name: "Georgia-Italic", size: 13)!,
                                                    boldItalic: NSFont(name: "Georgia-BoldItalic", size: 13)!, mono: .monospacedSystemFont(ofSize: 13, weight: .regular),
                                                    inks: ["link": .systemRed, "code": .systemGreen])
        var bold = LoomRun(location: 0, length: 4)
        bold.weight = "bold"
        var both = LoomRun(location: 5, length: 4)
        both.weight = "bold"
        both.italic = true
        both.underline = true
        var link = LoomRun(location: 10, length: 4)
        link.link = "l0"
        var code = LoomRun(location: 15, length: 4)
        code.mono = true
        code.color = .token("code")
        let spans = LoomParsedSpans(LoomRichText(string: "bold both link code", runs: [bold, both, link, code]))
        let request = LoomTextRequest(text: spans, font: font, maxWidth: 400)
        XCTAssertNil(backend.coreLayout(request, theme: .light, nativeFont: base, nativeInk: .black))
        let layout = try XCTUnwrap(backend.coreLayout(request, theme: .light, nativeFont: base, nativeInk: .black, nativeFaces: faces))
        let text = try XCTUnwrap(layout.selectionText)
        XCTAssertEqual(text.attribute(.font, at: 0, effectiveRange: nil) as? NSFont, faces.bold)
        XCTAssertEqual(text.attribute(.font, at: 5, effectiveRange: nil) as? NSFont, faces.boldItalic)
        XCTAssertNotNil(text.attribute(.underlineStyle, at: 5, effectiveRange: nil))
        var struck = LoomRun(location: 0, length: 4)
        struck.strike = true
        let strikes = LoomParsedSpans(LoomRichText(string: "bold", runs: [struck]))
        let native = try XCTUnwrap(backend.coreLayout(LoomTextRequest(text: strikes, font: font, maxWidth: 400), theme: .light, nativeFont: base, nativeInk: .black, nativeFaces: faces))
        XCTAssertNil(native.selectionText?.attribute(.strikethroughStyle, at: 0, effectiveRange: nil))
        let drawn = try XCTUnwrap(backend.coreLayout(LoomTextRequest(text: strikes, font: font, maxWidth: 400), theme: .light, nativeFont: base, nativeInk: .black))
        XCTAssertNotNil(drawn.selectionText?.attribute(.strikethroughStyle, at: 0, effectiveRange: nil))
        XCTAssertEqual((text.attribute(.foregroundColor, at: 10, effectiveRange: nil) as? NSColor)?.cgColor, .systemRed)
        XCTAssertEqual(text.attribute(.font, at: 15, effectiveRange: nil) as? NSFont, faces.mono)
        XCTAssertEqual((text.attribute(.foregroundColor, at: 15, effectiveRange: nil) as? NSColor)?.cgColor, .systemGreen)
        XCTAssertEqual(text.attribute(.foregroundColor, at: 4, effectiveRange: nil) as? NSColor, .black)
        XCTAssertEqual(layout.host.links.map(\.target), ["l0"])
        let filled = layout.host.withFills([(CGRect(x: 0, y: 0, width: 4, height: 1), NSColor.black.cgColor)],
                                           backgroundFills: [(CGRect(x: 0, y: 2, width: 4, height: 1), NSColor.black.cgColor)])
        XCTAssertEqual(filled.fills.map(\.rect), [CGRect(x: 0, y: 0, width: 4, height: 1)])
        XCTAssertEqual(filled.backgroundFills.map(\.rect), [CGRect(x: 0, y: 2, width: 4, height: 1)])
        let title = NSFont.systemFont(ofSize: 15, weight: .medium)
        let named = LoomCoreTextBackend.NativeFaces(bold: faces.bold, italic: faces.italic, boldItalic: faces.boldItalic, mono: faces.mono, named: ["title": title])
        var titled = LoomRun(location: 0, length: 5)
        titled.fontName = "title"
        titled.weight = "bold"
        var unknown = LoomRun(location: 6, length: 4)
        unknown.fontName = "missing"
        unknown.weight = "bold"
        let mixed = LoomParsedSpans(LoomRichText(string: "Title body", runs: [titled, unknown]))
        let shaped = try XCTUnwrap(backend.coreLayout(LoomTextRequest(text: mixed, font: font, maxWidth: 400), theme: .light, nativeFont: base, nativeInk: .black, nativeFaces: named))
        XCTAssertEqual(shaped.selectionText?.attribute(.font, at: 0, effectiveRange: nil) as? NSFont, title)
        XCTAssertEqual(shaped.selectionText?.attribute(.font, at: 6, effectiveRange: nil) as? NSFont, faces.bold)
    }
}

final class PreparedTextSharingTests: XCTestCase {
    private func renderPixels(_ box: TextBox, width: CGFloat = 240, height: CGFloat = 64) throws -> Data {
        let image = try XCTUnwrap(TextRasterizer.draw(
            box,
            color: LoomTheme.rgb(0x112233),
            size: CGSize(width: width, height: height),
            scale: 2,
            inset: Insets(),
            align: .start,
            space: LoomRasterSpace.sRGB
        ))
        return try XCTUnwrap(image.dataProvider?.data as Data?)
    }

    private func assertBoxParity(_ actual: TextBox, _ expected: TextBox, width: CGFloat = 240, height: CGFloat = 64, label: String) throws {
        XCTAssertEqual(actual.size, expected.size, label)
        XCTAssertEqual(actual.origins, expected.origins, label)
        XCTAssertEqual(actual.truncated, expected.truncated, label)
        XCTAssertEqual(actual.wrapped, expected.wrapped, label)
        XCTAssertEqual(actual.lineHeight, expected.lineHeight, label)
        XCTAssertEqual(actual.lines.count, expected.lines.count, label)
        XCTAssertEqual(actual.drawnGlyphs, expected.drawnGlyphs, label)
        XCTAssertEqual(actual.drawnPositions, expected.drawnPositions, label)
        XCTAssertEqual(actual.inks, expected.inks, label)
        XCTAssertEqual(actual.backgroundInks, expected.backgroundInks, label)
        XCTAssertEqual(actual.emojis.count, expected.emojis.count, label)
        XCTAssertEqual(try renderPixels(actual, width: width, height: height), try renderPixels(expected, width: width, height: height), label)
    }

    private func richSpans() -> Value {
        .list([
            .record(["text": .string("Match ")]),
            .record(["text": .string("highlighted"), "color": .string("accent"), "weight": .string("semibold"), "background": .string("accent")]),
            .record(["text": .string(" preview with ")]),
            .record(["text": .string("link"), "link": .string("https://telegram.org")]),
            .record(["text": .string(" and trailing words that wrap or truncate nicely")]),
        ])
    }

    private func emojiSpans() -> Value {
        .list([
            .record(["text": .string("Hello ")]),
            .record(["text": .string("🔥"), "emoji": .string("emoji:1")]),
            .record(["text": .string(" world with ")]),
            .record(["text": .string("✨"), "emoji": .string("emoji:2")]),
            .record(["text": .string(" custom emoji and ")]),
            .record(["text": .string("bold"), "weight": .string("bold"), "color": .string("accent")]),
            .record(["text": .string(" ")]),
            .record(["text": .string("🚀"), "emoji": .string("emoji:3")]),
            .record(["text": .string(" across lines")]),
        ])
    }

    func testPrepareWithSharedGroupsMatchesSerialLayoutAndMergesDuplicateWidths() throws {
        let prepared = TextSystem(theme: .light)
        prepared.sharedBoxes = nil
        let direct = TextSystem(theme: .light)
        direct.sharedBoxes = nil

        let spans = richSpans()
        let emojis = emojiSpans()
        let keys: [TextKey] = [
            TextKey(text: "", font: FontSpec(size: 14), lineLimit: 1, align: .start, strike: false, underline: false, ink: .token("text"), spans: spans),
            TextKey(text: "", font: FontSpec(size: 14), lineLimit: 2, align: .start, strike: false, underline: false, ink: .token("text"), spans: spans),
            TextKey(text: "", font: FontSpec(size: 15), lineLimit: 0, align: .start, strike: false, underline: false, ink: .token("text"), spans: emojis),
            TextKey(text: "**Bold** and [a link](https://telegram.org) in a long preview sentence", font: FontSpec(size: 13), lineLimit: 1, align: .start, strike: false, underline: false, markdown: "bold", ink: .token("text"), boldInk: .token("accent")),
            TextKey(text: "**Bold** and [a link](https://telegram.org) in a long wrapped sentence", font: FontSpec(size: 13), lineLimit: 2, align: .center, strike: false, underline: false, markdown: "bold", ink: .token("text"), boldInk: .token("accent")),
            TextKey(text: "مرحبا بالعالم 123 — café 👩🏽‍💻 with trailing words", font: FontSpec(size: 14), lineLimit: 1, align: .start, strike: false, underline: false, naturalAlignment: true),
            TextKey(text: "First line\nSecond line with extra words to wrap", font: FontSpec(size: 13), lineLimit: 2, align: .start, strike: false, underline: false),
            TextKey(text: "Short", font: FontSpec(size: 13), lineLimit: 1, align: .end, strike: false, underline: false),
        ]

        var jobs: [(key: TextKey, widths: [CGFloat])] = keys.map { ($0, [140]) }
        jobs.append((keys[0], [140, 84]))
        jobs.append((keys[1], [96]))
        jobs.append((keys[3], [72]))

        prepared.prepare(jobs)

        let checkWidths: [Int: [CGFloat]] = [
            0: [.greatestFiniteMagnitude, 140, 84],
            1: [.greatestFiniteMagnitude, 140, 96],
            2: [.greatestFiniteMagnitude, 140],
            3: [.greatestFiniteMagnitude, 140, 72],
            4: [.greatestFiniteMagnitude, 140],
            5: [.greatestFiniteMagnitude, 140],
            6: [.greatestFiniteMagnitude, 140],
            7: [.greatestFiniteMagnitude, 140],
        ]

        for (index, widths) in checkWidths.sorted(by: { $0.key < $1.key }) {
            let key = keys[index]
            for width in widths {
                let actual = try XCTUnwrap(prepared.cachedBox(key, width: width), "missing prepared box \(index) @\(width)")
                let expected = try XCTUnwrap(direct.layout(key, width: width, generation: nil))
                try assertBoxParity(actual, expected, width: 240, height: 120, label: "key \(index) @\(width)")
            }
        }
    }

    func testTruncateNaturalMatchesColdShapingAcrossRichSpansAlignmentsAndThemeRecolor() throws {
        let warm = TextSystem(theme: .light)
        warm.sharedBoxes = nil
        let cold = TextSystem(theme: .light)
        cold.sharedBoxes = nil

        let spans = richSpans()
        let cases: [TextKey] = [
            TextKey(text: "", font: FontSpec(size: 14), lineLimit: 1, align: .start, strike: false, underline: false, ink: .token("text"), spans: spans, truncation: 0),
            TextKey(text: "", font: FontSpec(size: 14), lineLimit: 1, align: .center, strike: false, underline: false, ink: .token("text"), spans: spans, truncation: 1),
            TextKey(text: "", font: FontSpec(size: 14), lineLimit: 1, align: .end, strike: false, underline: false, ink: .token("text"), spans: spans, truncation: 2),
            TextKey(text: "**Bold** headline with a [link](https://telegram.org) that truncates", font: FontSpec(size: 13), lineLimit: 1, align: .start, strike: false, underline: false, markdown: "bold", ink: .token("text"), boldInk: .token("accent"), truncation: 0),
            TextKey(text: "مرحبا بالعالم 123 — long arabic title for truncation", font: FontSpec(size: 14), lineLimit: 1, align: .start, strike: false, underline: false, naturalAlignment: true),
        ]

        for (i, key) in cases.enumerated() {
            let natural = warm.box(for: key)
            let fullLine = try XCTUnwrap(natural.lines.first)
            for width: CGFloat in [12, 48, 96, 150] {
                let actual = try XCTUnwrap(warm.layout(key, width: width, generation: nil))
                let expected = try XCTUnwrap(cold.layout(key, width: width, generation: nil))
                try assertBoxParity(actual, expected, label: "truncateNatural \(i) @\(width)")
                if width >= 48 && actual.truncated {
                    XCTAssertTrue(actual.truncationSource === fullLine, "expected fast truncation reuse for case \(i) @\(width)")
                }
            }
        }

        let themedKey = cases[0]
        _ = warm.box(for: themedKey)
        warm.theme = .dark
        let recoloredNatural = try XCTUnwrap(warm.cachedBox(themedKey, width: .greatestFiniteMagnitude))
        XCTAssertNotNil(recoloredNatural.inkColors)
        let darkWarm = try XCTUnwrap(warm.layout(themedKey, width: 88, generation: nil))
        let darkCold = TextSystem(theme: .dark)
        darkCold.sharedBoxes = nil
        let darkExpected = try XCTUnwrap(darkCold.layout(themedKey, width: 88, generation: nil))
        try assertBoxParity(darkWarm, darkExpected, label: "recolored dark truncation")
    }

    func testRichLabelEmojiInternedAttributesMatchOverlappingFallback() throws {
        let theme = LoomTheme.light
        let font = theme.font(FontSpec(size: 15))
        let style = LoomCoreTextBackend.Style(font: font)
        let key = TextKey(text: "", font: FontSpec(size: 15), lineLimit: 0, align: .start, strike: false, underline: false, ink: .token("text"), spans: emojiSpans())
        let rich = TextSystem.spanText(key.spans, markdown: "", boldInk: nil)
        let built = LoomCoreTextBackend.richLabel(rich, key, style, font, theme: theme, scale: 2)
        let storage = built.label.bridged
        for emoji in rich.emojis {
            let attrs = storage.attributes(at: emoji.range.location, effectiveRange: nil)
            XCTAssertEqual(attrs[.foregroundColor] as? NSColor, NSColor.clear)
            XCTAssertNil(attrs[LoomCoreTextBackend.inkKey])
            XCTAssertEqual((attrs[.font] as? NSFont)?.pointSize, font.pointSize)
        }
        let plainAttrs = storage.attributes(at: 0, effectiveRange: nil)
        XCTAssertNotNil(plainAttrs[.foregroundColor])
        XCTAssertEqual(plainAttrs[LoomCoreTextBackend.inkKey] as? Int, 0)

        var styledEmoji = LoomRun(location: 0, length: 2)
        styledEmoji.emoji = "emoji:styled"
        styledEmoji.weight = "bold"
        styledEmoji.underline = true
        let styledRich = LoomRichText(string: "🔥x", runs: [styledEmoji])
        let styledBuilt = LoomCoreTextBackend.richLabel(styledRich, key, style, font, theme: theme, scale: 2)
        let styledAttrs = styledBuilt.label.bridged.attributes(at: 0, effectiveRange: nil)
        XCTAssertEqual(styledAttrs[.foregroundColor] as? NSColor, NSColor.clear)
        XCTAssertNil(styledAttrs[LoomCoreTextBackend.inkKey])
        XCTAssertEqual(styledAttrs[LoomCoreTextBackend.underlineKey] as? Bool, true)
    }

    func testLabelFastASCIIAndNewlinePredicates() {
        let font = NSFont.systemFont(ofSize: 13)
        XCTAssertTrue(LoomCoreTextBackend.Label("Hello", font: font).startsWithLetter)
        XCTAssertTrue(LoomCoreTextBackend.Label("Привет", font: font).startsWithLetter)
        XCTAssertFalse(LoomCoreTextBackend.Label("123", font: font).startsWithLetter)
        XCTAssertFalse(LoomCoreTextBackend.Label("", font: font).startsWithLetter)
        XCTAssertFalse(LoomCoreTextBackend.Label("Single line", font: font).containsNewline)
        XCTAssertTrue(LoomCoreTextBackend.Label("Line 1\nLine 2", font: font).containsNewline)
        XCTAssertTrue(LoomCoreTextBackend.Label("Line 1\rLine 2", font: font).containsNewline)
        XCTAssertTrue(LoomCoreTextBackend.Label("Line 1\u{2028}Line 2", font: font).containsNewline)
        XCTAssertFalse(LoomCoreTextBackend.Label("", font: font).containsNewline)
    }

    func testPrepareDeferredLearnsWrappedWidthsExceptDuringLiveResize() throws {
        let doc = try Document(data: LoomCompiler.compile("""
        VStack(alignment: .leading) {
            Text("A sufficiently long sentence that definitely wraps when constrained to a narrow column").id("long")
            Text("Hi").id("short")
        }.frame(width: 120)
        """).encoded())
        let view = LoomView(document: doc, theme: .light, frame: NSRect(x: 0, y: 0, width: 120, height: 200))
        view.updateNow()
        let long = try XCTUnwrap(view.element(id: "long"))
        let short = try XCTUnwrap(view.element(id: "short"))
        let system = TextSystem(theme: .light)
        system.sharedBoxes = nil
        let longKey = TextSystem.key(text: long.style.text, like: long)
        let shortKey = TextSystem.key(text: short.style.text, like: short)

        system.setLiveResizing(true)
        system.prepare([(longKey, [90]), (shortKey, [90])], exact: Set([0, 1]))
        system.learnWrappedWidth(long.node, longKey, 90)
        system.learnWrappedWidth(short.node, shortKey, 90)
        XCTAssertEqual(system.learnedWidths(long.node), [])
        XCTAssertEqual(system.learnedWidths(short.node), [])

        system.setLiveResizing(false)
        system.learnWrappedWidth(long.node, longKey, 90)
        system.learnWrappedWidth(short.node, shortKey, 90)
        XCTAssertEqual(system.learnedWidths(long.node), [90])
        XCTAssertEqual(system.learnedWidths(short.node), [])
    }

    func testPlainEllipsisCacheHandlesManyFontsAndReset() throws {
        let system = TextSystem(theme: .light)
        system.sharedBoxes = nil
        for step in 0..<72 {
            let size = CGFloat(10 + step)
            let key = TextKey(
                text: "A long preview string that always truncates across every font size in this test",
                font: FontSpec(size: size, weight: step.isMultiple(of: 2) ? "regular" : "semibold"),
                lineLimit: 1,
                align: .start,
                strike: false,
                underline: false
            )
            let box = try XCTUnwrap(system.layout(key, width: 80, generation: nil))
            XCTAssertTrue(box.truncated)
            let line = try XCTUnwrap(box.lines.first)
            let runs = try XCTUnwrap(CTLineGetGlyphRuns(line) as? [CTRun])
            let token = try XCTUnwrap(runs.first { (CTRunGetAttributes($0) as NSDictionary)[LoomCoreTextBackend.truncationTokenKey.rawValue] != nil })
            let tokenFont = try XCTUnwrap((CTRunGetAttributes(token) as NSDictionary)[kCTFontAttributeName as String] as? NSFont)
            XCTAssertEqual(tokenFont.pointSize, size, accuracy: 0.01)
        }
        system.reset()
        let afterResetKey = TextKey(text: "A long preview string that truncates after reset", font: FontSpec(size: 16), lineLimit: 1, align: .start, strike: false, underline: false)
        let box = try XCTUnwrap(system.layout(afterResetKey, width: 60, generation: nil))
        XCTAssertTrue(box.truncated)
    }

    func testCoreTextBackendForegroundColorAndFieldMetrics() throws {
        let cg = CGColor(srgbRed: 0.2, green: 0.4, blue: 0.6, alpha: 0.8)
        let ns = NSColor(srgbRed: 0.7, green: 0.3, blue: 0.1, alpha: 1.0)
        let cgAttrs: NSDictionary = [kCTForegroundColorAttributeName as NSString: cg]
        let nsAttrs: NSDictionary = [NSAttributedString.Key.foregroundColor.rawValue as NSString: ns]
        XCTAssertEqual(LoomCoreTextBackend.foregroundColor(cgAttrs), cg)
        XCTAssertEqual(LoomCoreTextBackend.foregroundColor(nsAttrs), ns.cgColor)
        XCTAssertNil(LoomCoreTextBackend.foregroundColor([:]))

        let font = LoomTheme.light.font(FontSpec(size: 14))
        let metrics = try XCTUnwrap(TextSystem.fieldMetrics(font))
        XCTAssertGreaterThan(metrics.height, 0)
        XCTAssertGreaterThan(metrics.baseline, 0)
        XCTAssertLessThanOrEqual(metrics.baseline, metrics.height)
    }

    func testPrepareKeepsTheRequestedUnicodeIndices() throws {
        var theme = LoomTheme.light
        theme.nativeFonts["nativeCaption"] = NSFont.systemFont(ofSize: 13)
        let system = TextSystem(theme: theme)
        system.sharedBoxes = nil
        var key = TextKey(text: "Caf\u{e9} with friends", font: FontSpec(style: "nativeCaption"), lineLimit: 1, align: .start, strike: false, underline: false)
        let natural = system.box(for: key)
        defer { withExtendedLifetime(natural) {} }
        key.text = "Cafe\u{301} with friends"
        system.prepare([(key: key, widths: [44])])
        let source = try XCTUnwrap(system.cachedBox(key, width: 44)?.truncationSource)
        XCTAssertEqual(CTLineGetStringRange(source).length, key.text.utf16.count)
    }
}
