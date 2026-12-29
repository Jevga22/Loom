import Foundation
@testable import LoomCore
import XCTest

final class TextMorphPlanTests: XCTestCase {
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
}
