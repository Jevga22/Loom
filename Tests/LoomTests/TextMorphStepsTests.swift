import Foundation
@testable import LoomCore
import XCTest

final class TextMorphStepsTests: XCTestCase {
    private func text(_ string: String, x: CGFloat = 0, width: CGFloat = 10, style: Int = 0) -> LoomTextMorph.Text {
        var text = LoomTextMorph.Text(string)
        for letter in LoomTextMorph.letters(of: string) {
            text.add(letter, line: 0, frame: CGRect(x: x + CGFloat(letter.units.lowerBound) * width, y: 0, width: width, height: 20), baseline: 15, style: style)
        }
        return text
    }

    private func morph(_ old: LoomTextMorph.Text, _ new: LoomTextMorph.Text, shift: CGPoint = .zero, curve: LoomCurve? = nil, interrupting running: LoomTextMorph? = nil, at time: Double = 0) throws -> LoomTextMorph {
        try XCTUnwrap(LoomTextMorph(from: old, to: new, sameInk: true, shift: shift, curve: curve, interrupting: running, at: time))
    }

    func testAnInterruptedMorphGoesOnFromTheShownLetters() throws {
        let first = try morph(text("Follow"), text("Following"), shift: CGPoint(x: 12, y: 0))
        let shown = first.steps(at: 0.12)
        let next = try morph(text("Following"), text("Follows"), interrupting: first, at: 0.12).steps(at: 0.12)
        XCTAssertEqual(next.filter(\.isNew).map(\.pose), shown.prefix(6).map(\.pose))
        XCTAssertEqual(next.filter { !$0.isNew }.map(\.pose), shown.suffix(3).map(\.pose))
        let settled = try morph(text("Following"), text("Follows"), interrupting: first, at: 1).steps(at: 1)
        XCTAssertTrue(settled.allSatisfy { $0.pose == .rest })
    }

    func testAnInterruptedMorphWithTheSameCountButDifferentLetterPositionsStartsFresh() throws {
        let first = try morph(text("abc"), text("ab c"), shift: CGPoint(x: 12, y: 0))
        let old = text("a bc"), new = text("a bcd")
        XCTAssertEqual(first.new.letters.count, old.letters.count)
        XCTAssertNotEqual(first.new.letters, old.letters)
        let next = try morph(old, new, interrupting: first, at: 0.12)
        XCTAssertEqual(next.steps(at: 0.12), try morph(old, new, at: 0.12).steps(at: 0.12))
    }

    func testLinesLeaveAndEnterFromTheTop() {
        func lines(_ count: Int) -> LoomTextMorph.Text {
            var text = LoomTextMorph.Text(String(repeating: "a", count: count))
            for line in 0..<count { text.add(LoomTextMorph.Part(LoomTextMorph.Letter(bytes: line..<line + 1, units: line..<line + 1), frame: CGRect(x: 0, y: line * 20, width: 90, height: 20))) }
            return text
        }
        let morph = LoomTextMorph(linesFrom: lines(3), to: lines(5), keeping: [], shift: CGPoint(x: 6, y: 0), curve: nil, at: 0)
        XCTAssertEqual(morph.new.frame(of: 4), CGRect(x: 0, y: 80, width: 90, height: 20))
        XCTAssertEqual(morph.steps(at: 0).map(\.pose), Array(repeating: LoomTextMorph.Pose(x: 6), count: 3))
        let steps = morph.steps(at: 0.16), entering = steps.filter(\.isNew)
        XCTAssertEqual(steps.filter { !$0.isNew }.map(\.letter), [1, 2])
        XCTAssertEqual(entering.map(\.letter), [0, 1])
        XCTAssertGreaterThan(entering[0].pose.opacity, entering[1].pose.opacity)
        XCTAssertLessThan(entering[0].pose.y, entering[1].pose.y)
        XCTAssertTrue(morph.isRunning(at: 0.43))
        XCTAssertFalse(morph.isRunning(at: 0.45))
        XCTAssertTrue(morph.steps(at: 0.45).allSatisfy { $0.isNew && $0.pose == .rest })
    }

    func testSharedLineWindowCoalescingBandsAndUnicodeSpaceTrimming() {
        let changed = LoomTextMorph.changedLines(old: [0..<4, 4..<8, 8..<12], new: [0..<4, 4..<10, 10..<14], window: (5..<7, 5..<9))
        XCTAssertEqual(changed.old, 1..<2)
        XCTAssertEqual(changed.new, 1..<2)
        let runs = LoomTextMorph.coalescedRuns(in: 0..<4) { $0 < 2 ? CGPoint(x: 0, y: 10) : CGPoint(x: 5, y: 10) }
        XCTAssertEqual(runs.map(\.lines), [0..<2, 2..<4])
        XCTAssertEqual(runs.map(\.move), [CGPoint(x: 0, y: 10), CGPoint(x: 5, y: 10)])
        XCTAssertEqual(LoomTextMorph.lineCut(baseline: 15, descent: 3, nextBaseline: 35, nextAscent: 11), 21)
        XCTAssertEqual(LoomTextMorph.bandGroups(in: 0..<320).count, LoomTextMorph.maxBands)
        XCTAssertTrue(LoomTextMorph.bandGroups(in: 2..<2).isEmpty)
        let spaced = "\u{00a0} hi \u{2003}"
        let trimmed = LoomTextMorph.trimSpaces(in: spaced, bytes: 0..<spaced.utf8.count)
        XCTAssertEqual(String(decoding: Array(spaced.utf8)[trimmed], as: UTF8.self), "hi")
        let control = "\u{0001}x\u{0002}"
        XCTAssertEqual(LoomTextMorph.trimSpaces(in: control, bytes: 0..<control.utf8.count), 0..<3)
    }
}
