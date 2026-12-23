import Foundation
@testable import LoomCore
@testable import LoomUI
import XCTest

final class TextMorphPlanTests: XCTestCase {
    private final class FixedShaper: LoomTextShaper {
        func clusters(of text: String, style: LoomClusterStyle) -> [LoomGlyphCluster] {
            (0 ..< text.utf16.count).map { index in
                let unit = (text as NSString).character(at: index)
                return LoomGlyphCluster(range: NSRange(location: index, length: 1), advance: 10, rightToLeft: (0x0590 ... 0x08FF).contains(unit))
            }
        }
    }

    #if canImport(AppKit) && canImport(CoreText)
    private let font = LoomFont.systemFont(ofSize: 13)
    #else
    private let font = LoomFont(name: "Fixed", size: 13, ascender: 12, descender: -3, capHeight: 9)
    #endif

    private func text(_ rows: [String], at: CGPoint = .zero) -> TextMorphText<LoomClusterLine> {
        let string = rows.joined()
        let breaker = LoomClusterText([.init(string, style: LoomClusterStyle(font: font))], shaper: FixedShaper()).breaker()
        var start = 0
        let lines = rows.map { row in
            defer { start += row.utf16.count }
            return breaker.line(at: start, count: row.utf16.count)
        }
        return TextMorphText(lines: lines, origins: rows.indices.map { CGPoint(x: 0, y: 15 + CGFloat($0) * 20) }, string: string as NSString, at: at)
    }

    private func plan(_ old: [String], _ new: [String]) -> TextMorphWindowPlan<LoomClusterLine> {
        TextMorphWindowPlan(from: text(old), to: text(new),
                            window: TextMorphDiff.window(old.joined() as NSString, new.joined() as NSString, expandToSpace: true))
    }

    private func raster(_ rows: Int, scale: CGFloat = 1) -> TextMorphRaster {
        TextMorphRaster(width: Int(200 * scale), height: Int(CGFloat(rows) * 20 * scale), scale: scale, outset: CGSize(width: 2, height: 3))
    }

    private func glyph(_ location: Int, line: Int = 0, x: CGFloat, y: CGFloat = 0, width: CGFloat = 8, style: Int = 0) -> TextMorphGlyph {
        TextMorphGlyph(location: location, line: line, ink: CGPoint(x: x, y: y), frame: CGRect(x: x, y: y, width: width, height: 10), cell: .zero, style: style)
    }

    func testTimingFollowsTheCurveWithinItsLimits() {
        let plain = TextMorphTiming(curve: nil)
        XCTAssertEqual(plain.duration, 0.32)
        XCTAssertEqual(plain.settle, 0.32)
        XCTAssertEqual(plain.lead, 0.096, accuracy: 1e-9)
        let short = TextMorphTiming(curve: LoomCurve(kind: .timing("linear"), duration: 0.05, delay: 0.2))
        XCTAssertEqual(short.duration, 0.15)
        XCTAssertEqual(short.settle, 0.25, accuracy: 1e-9)
        XCTAssertEqual(short.fadeOut, plain.fadeOut)
        XCTAssertEqual(TextMorphTiming(curve: LoomCurve(kind: .timing("linear"), duration: 3, delay: 0)).duration, 0.6)
        XCTAssertEqual(plain.step(lines: 1), 0)
        XCTAssertEqual(plain.step(lines: 2), 0.025)
        XCTAssertEqual(plain.step(lines: 129), 0.001, accuracy: 1e-9)
    }

    func testBandsStartOneAfterAnotherAndEndTogetherWithTheLastOne() {
        XCTAssertEqual(TextMorphBandTiming(count: 0).end, 0)
        XCTAssertEqual(TextMorphBandTiming(count: 1).end, 0.32, accuracy: 1e-9)
        XCTAssertEqual(TextMorphBandTiming(count: 2).step, 0.03)
        XCTAssertEqual(TextMorphBandTiming(count: 101).end, 0.62, accuracy: 1e-9)
    }

    func testAKeptGlyphMovesByItsInkAndTheRestFade() {
        let old = [glyph(0, x: 0), glyph(1, x: 10), glyph(2, line: 1, x: 0, y: 20)]
        let new = [glyph(0, x: 30), glyph(5, line: 1, x: 40, y: 20)]
        let timing = TextMorphTiming(curve: nil)
        let plan = TextMorphGlyphPlan(from: old, to: new, pairs: [0: 0, 1: 0], sameInk: true, shift: CGPoint(x: 1, y: 2), timing: timing, lines: 2)
        XCTAssertEqual(plan.moves, [.init(old: 0, new: 0, from: CGPoint(x: 5, y: 7), ghost: nil)])
        XCTAssertEqual(plan.removed, [.init(glyph: 1, delay: 0), .init(glyph: 2, delay: 0.025)])
        XCTAssertEqual(plan.inserted, [.init(glyph: 1, delay: timing.lead + 0.025)])
        XCTAssertEqual(plan.removalEnd, timing.fadeOut + 0.025, accuracy: 1e-9)
        XCTAssertEqual(plan.insertionEnd, timing.lead + 0.025 + timing.fadeIn, accuracy: 1e-9)
    }

    func testAGlyphThatLooksDifferentCrossfadesWithItsOldPicture() throws {
        func ghost(_ new: TextMorphGlyph, sameInk: Bool = true) -> TextMorphGlyphPlan.Ghost? {
            TextMorphGlyphPlan(from: [glyph(0, x: 0)], to: [new], pairs: [0: 0], sameInk: sameInk, shift: CGPoint(x: 0, y: 3),
                               timing: TextMorphTiming(curve: nil), lines: 1).moves[0].ghost
        }
        XCTAssertNil(ghost(glyph(0, x: 20)))
        XCTAssertNotNil(ghost(glyph(0, x: 20), sameInk: false))
        XCTAssertNotNil(ghost(glyph(0, x: 20, style: 1)))
        XCTAssertEqual(ghost(glyph(0, x: 20, width: 9)), .init(from: CGPoint(x: 4, y: 8), to: CGPoint(x: 24, y: 5)))
    }

    func testDelaysCountFromTheFirstEditedLine() {
        let old = [glyph(0, line: 7, x: 0)], new = [glyph(1, line: 8, x: 0)]
        let edited = TextMorphGlyphPlan.editedLines(old, new)
        XCTAssertEqual(edited.first, 7)
        XCTAssertEqual(edited.count, 2)
        let plan = TextMorphGlyphPlan(from: old, to: new, pairs: [:], sameInk: true, shift: .zero, timing: TextMorphTiming(curve: nil), lines: edited.count, firstLine: edited.first)
        XCTAssertEqual(plan.removed.map(\.delay), [0])
        XCTAssertEqual(plan.inserted[0].delay, 0.121, accuracy: 1e-9)
        XCTAssertEqual(TextMorphGlyphPlan.editedLines([], []).count, 1)
    }

    func testOnlyTheEditedLineIsRedrawn() throws {
        let plan = plan(["aaa bbb ", "ccc ddd ", "eee fff"], ["aaa bbb ", "ccc dxd ", "eee fff"])
        XCTAssertEqual(plan.oldLines, 1..<2)
        XCTAssertEqual(plan.newLines, 1..<2)
        XCTAssertTrue(plan.keepsLines)
        let ranges = plan.redrawnRanges(wholeLines: false)
        XCTAssertEqual(ranges.new, NSRange(location: 12, length: 3))
        let slices = try XCTUnwrap(plan.slices(in: raster(3), shift: .zero, wholeLines: false, limit: 600))
        XCTAssertEqual(slices.kept.count, 3)
        XCTAssertFalse(slices.kept.contains(where: \.moves))
        XCTAssertEqual(slices.kept[0].top, 0)
        XCTAssertEqual(slices.kept[1].top, slices.kept[0].bottom)
        XCTAssertEqual(slices.kept[2].top, slices.kept[1].bottom)
        XCTAssertEqual(slices.kept[2].bottom, 60)
        XCTAssertEqual(slices.kept[1].left, 0)
        XCTAssertEqual(slices.kept[1].right, 37)
        XCTAssertEqual(slices.uncovered.map(\.minX), [35])
        XCTAssertEqual(slices.uncovered.map(\.maxX), [198])
    }

    func testAnInsertedLineMovesTheLinesBelowIt() throws {
        let plan = plan(["aaa\n", "bbb\n", "ccc"], ["aaa\n", "xxx\n", "bbb\n", "ccc"])
        let slices = try XCTUnwrap(plan.slices(in: raster(4), shift: CGPoint(x: 0, y: 5), wholeLines: false, limit: 600))
        let moved = try XCTUnwrap(slices.kept.last)
        XCTAssertEqual(moved.offset, CGPoint(x: 0, y: 15))
        XCTAssertEqual(moved.bottom, 80)
        XCTAssertEqual(slices.kept.first?.offset, CGPoint(x: 0, y: -5))
    }

    func testAWordThatWrapsMovesFromItsOldLine() throws {
        let plan = plan(["aa bb ", "cc"], ["aa xxx ", "bb cc"])
        let slices = try XCTUnwrap(plan.slices(in: raster(2), shift: .zero, wholeLines: false, limit: 600))
        XCTAssertTrue(slices.kept.contains { $0.offset == CGPoint(x: -30, y: 20) })
        XCTAssertTrue(slices.kept.contains { $0.offset == CGPoint(x: 30, y: 0) })
        XCTAssertNil(plan.slices(in: raster(2), shift: .zero, wholeLines: false, limit: 1))
    }

    func testRightToLeftLinesAreRedrawnWhole() throws {
        let plan = plan(["aaa\n", "\u{5d0}\u{5d1} \u{5d2}\n", "ccc"], ["aaa\n", "\u{5d0}\u{5d1} \u{5d3}\n", "ccc"])
        XCTAssertTrue(plan.redrawsWholeLines)
        let ranges = plan.redrawnRanges(wholeLines: true)
        XCTAssertEqual(ranges.old, NSRange(location: 4, length: 5))
        XCTAssertEqual(ranges.new, NSRange(location: 4, length: 5))
        let slices = try XCTUnwrap(plan.slices(in: raster(3), shift: .zero, wholeLines: true, limit: 600))
        XCTAssertEqual(slices.kept.count, 2)
        XCTAssertEqual(slices.uncovered.count, 1)
        XCTAssertEqual(slices.uncovered[0].width, 200)
    }

    func testBandsCoverThePictureAndStayBounded() {
        let rows = (0..<400).map { "row \($0)\n" }
        let long = text(rows)
        let bands = long.bands(0..<400, in: raster(400, scale: 2))
        XCTAssertLessThanOrEqual(bands.count, TextMorphText<LoomClusterLine>.maxBands)
        XCTAssertEqual(bands.first?.top, 0)
        XCTAssertEqual(bands.last?.bottom, 16000)
        for (a, b) in zip(bands, bands.dropFirst()) { XCTAssertEqual(a.bottom, b.top) }
        XCTAssertTrue(long.bands(3..<3, in: raster(400)).isEmpty)
    }

    func testWithoutAWindowEveryLineIsReplaced() {
        let old = text(["aaa\n", "bbb"]), new = text(["aaa\n", "ccc"])
        let plan = TextMorphWindowPlan(from: old, to: new, window: nil)
        XCTAssertFalse(plan.keepsLines)
        let bands = plan.bands(oldRaster: raster(2), newRaster: raster(2), shift: .zero)
        XCTAssertTrue(bands.kept.isEmpty)
        XCTAssertEqual(bands.old.count, 2)
        XCTAssertEqual(bands.new.count, 2)
    }

    func testFillsAreClippedToTheChangedPlaces() {
        let clips = TextMorphFills.leaving([glyph(0, line: 1, x: 0, y: 20), glyph(1, x: 10), glyph(2, x: 30)], shift: CGPoint(x: 1, y: 0))
        XCTAssertEqual(clips, [CGRect(x: 9, y: -4, width: 32, height: 18), CGRect(x: -1, y: 16, width: 12, height: 18)])
        XCTAssertEqual(TextMorphFills.clipped(CGRect(x: 0, y: 0, width: 20, height: 10), to: clips), [CGRect(x: 9, y: 0, width: 11, height: 10)])
        XCTAssertTrue(TextMorphFills.clipped(CGRect(x: 100, y: 0, width: 20, height: 10), to: clips).isEmpty)
    }
}
