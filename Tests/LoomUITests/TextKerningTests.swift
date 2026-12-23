import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class TextKerningTests: XCTestCase {
    private func box(_ source: String, width: CGFloat = 600, theme: LoomTheme = .light, state: String = "") throws -> (TextBox, LoomView) {
        let doc = try Document(data: LoomCompiler.compile("\(state)\nZStack(alignment: .topLeading) { \(source) }").encoded())
        let view = LoomView(document: doc, theme: theme, frame: NSRect(x: 0, y: 0, width: width, height: 200))
        view.updateNow()
        var found: TextBox?
        view.runtime.root.forEachDescendant { if $0.style.id == "t" { found = $0.textLayout as? TextBox } }
        return (try XCTUnwrap(found), view)
    }

    private func positions(_ line: CTLine) -> [CGFloat] {
        var out: [CGFloat] = []
        for run in CTLineGetGlyphRuns(line) as? [CTRun] ?? [] {
            let n = CTRunGetGlyphCount(run)
            var p = [CGPoint](repeating: .zero, count: n)
            CTRunGetPositions(run, CFRange(location: 0, length: 0), &p)
            out += p.map(\.x)
        }
        return out
    }

    func testKerningMatchesAttributedStringKern() throws {
        for (text, kern) in [("0000 0000 0000", 0.9), ("UQAR EBVW 7c2G", 0.55), ("Sakura Foxes", -0.4)] {
            let (kerned, _) = try box("Text(\"\(text)\").font(size: 13).kerning(\(kern)).id(\"t\")")
            let (plain, _) = try box("Text(\"\(text)\").font(size: 13).id(\"t\")")
            let attributed = NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: 13), .kern: CGFloat(kern)])
            let host = try XCTUnwrap(TextSystem.shapeAttributedText(attributed, maxWidth: .greatestFiniteMagnitude, alignment: .leading))
            XCTAssertEqual(kerned.size.width, host.size.width, accuracy: 0.01, text)
            XCTAssertEqual(kerned.size.height, plain.size.height, text)
            XCTAssertEqual(kerned.origins.first?.y ?? -1, host.origins.first?.y ?? -2, accuracy: 0.01, text)
            let got = positions(try XCTUnwrap(kerned.lines.first))
            let want = positions(try XCTUnwrap(host.lines.first))
            XCTAssertEqual(got.count, want.count, text)
            for (a, b) in zip(got, want) { XCTAssertEqual(a, b, accuracy: 0.001, text) }
            XCTAssertNotEqual(kerned.size.width, plain.size.width, text)
            XCTAssertEqual(Double(kerned.size.width), ceil(LoomTextMeasure.measure(text, font: .record(["size": .int(13), "kern": .double(kern)]), maxWidth: nil, lineLimit: nil, exact: true)[0]), accuracy: 0.01, text)
        }
    }

    func testKerningSurvivesTheTrailingPaddingOfASpanBackground() {
        let ts = TextSystem(theme: .light)
        ts.sharedBoxes = nil
        func width(_ fields: [String: Value]) -> CGFloat {
            var key = TextKey(text: "", font: FontSpec(size: 13), lineLimit: 0, align: .start, strike: false, underline: false)
            key.spans = .list([.record(fields), .record(["text": .string("after")])])
            key.kern = 2
            return ts.box(for: key).size.width
        }
        let plain = width(["text": .string("code"), "color": .string("accent")])
        let marked = width(["text": .string("code"), "color": .string("accent"), "background": .string("accent")])
        XCTAssertEqual(marked - plain, LoomBackgroundFigure.plainPadding)
    }

    func testKerningTruncatesWithAKernedEllipsisAndChangesTheKey() throws {
        let (cut, _) = try box("Text(\"EQDtFpEwcFAEcRe5mLVh2N6C0x\").font(size: 13).kerning(1).lineLimit(1).frame(width: 90).id(\"t\")")
        XCTAssertTrue(cut.truncated)
        XCTAssertLessThanOrEqual(cut.size.width, 90)
        let (a, _) = try box("Text(\"abc\").kerning(1).id(\"t\")")
        let (b, _) = try box("Text(\"abc\").kerning(2).id(\"t\")")
        XCTAssertNotEqual(a.key, b.key)
        XCTAssertLessThan(a.size.width, b.size.width)
    }

    func testKerningFollowsStateAndRelaysOut() throws {
        let (first, view) = try box("Text(\"abc def\").kerning(k).id(\"t\")", state: "state k = 0\non wider { k = 2 }")
        XCTAssertTrue(view.handle("wider"))
        view.updateNow()
        var element: Element?
        view.runtime.root.forEachDescendant { if $0.style.id == "t" { element = $0 } }
        let wider = try XCTUnwrap(element?.textLayout as? TextBox)
        XCTAssertEqual(wider.size.width, first.size.width + 14, accuracy: 1)
        XCTAssertEqual(Double(element?.frame.width ?? 0), Double(wider.size.width), accuracy: 0.5)
    }

    func testKerningOnANativeMenloFontMatchesTheHostAddressGrid() throws {
        let menlo = try XCTUnwrap(NSFont(name: "Menlo-Regular", size: 11.5))
        var theme = LoomTheme.light
        theme.nativeFonts["address"] = menlo
        let kern = 0.08 * NSAttributedString(string: "0", attributes: [.font: menlo]).size().width
        for (text, width, lines) in [("EQDt FpEw cFAE", CGFloat(600), 1), ("EQDt FpEw cFAE cRe5 mLVh 2N6C 0xAb cdEF 1234 5678 9abc defg", CGFloat(120), 0)] {
            let (kerned, _) = try box("Text(\"\(text)\").font(.address).kerning(\(kern)).id(\"t\")", width: width, theme: theme)
            let attributed = NSAttributedString(string: text, attributes: [.font: menlo, .kern: kern])
            let host = try XCTUnwrap(TextSystem.shapeAttributedText(attributed, maxWidth: width, alignment: .leading, lineLimit: lines == 0 ? nil : lines))
            XCTAssertEqual(kerned.lines.count, host.lines.count, text)
            XCTAssertEqual(kerned.size.width, host.size.width, accuracy: 0.01, text)
            for (a, b) in zip(kerned.lines, host.lines) {
                XCTAssertEqual(CTLineGetStringRange(a).location, CTLineGetStringRange(b).location, text)
                let got = positions(a), want = positions(b)
                XCTAssertEqual(got.count, want.count, text)
                for (x, y) in zip(got, want) { XCTAssertEqual(x, y, accuracy: 0.001, text) }
            }
            let measured = LoomTextMeasure.measure(text, font: .record(["size": .double(11.5), "name": .string("Menlo-Regular"), "kern": .double(Double(kern))]), maxWidth: lines == 0 ? .double(Double(width)) : nil, lineLimit: nil)
            XCTAssertEqual(measured[0], Double(host.size.width), accuracy: 0.01, text)
            XCTAssertEqual(Int(measured[2]), host.lines.count, text)
        }
    }
}
