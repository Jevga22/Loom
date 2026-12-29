@testable import LoomCore
import XCTest

final class TextRollTests: XCTestCase {
    private func spec(_ fields: [String: Value]) -> TextRollSpec? {
        TextRollSpec(.record(LoomRecord(["curve": .string("linear"), "duration": .double(2)].merging(fields) { $1 })))
    }

    func testARollWaitsForItsDelayAndPlaysEachStartOnce() {
        var playback = TextRollPlayback()
        let first = spec(["at": .double(10), "delay": .double(1)])
        XCTAssertEqual(playback.phase(first, at: 10, media: 10, on: { $0 }), .waiting)
        XCTAssertEqual(playback.phase(first, at: 11, media: 11, on: { $0 }), .rolling(0))
        XCTAssertEqual(playback.phase(first, at: 11.5, media: 11.5, on: { $0 }), .rolling(0.25))
        XCTAssertEqual(playback.phase(first, at: 13, media: 13, on: { $0 }), .text)
        XCTAssertEqual(playback.phase(spec(["pending": .bool(true)]), at: 13, media: 13, on: { $0 }), .pending)
        XCTAssertEqual(playback.phase(first, at: 11.5, media: 11.5, on: { $0 }), .text)
        XCTAssertEqual(playback.phase(spec(["at": .double(14)]), at: 15, media: 15, on: { $0 }), .rolling(0.5))
    }

    func testAStoppedPastOrMissingRollShowsTheText() {
        var playback = TextRollPlayback()
        let running = spec(["at": .double(10)])
        XCTAssertEqual(playback.phase(running, at: 11, media: 11, on: { $0 }), .rolling(0.5))
        playback.stop()
        XCTAssertEqual(playback.phase(running, at: 11, media: 11, on: { $0 }), .text)
        XCTAssertEqual(playback.phase(spec(["at": .double(5)]), at: 11, media: 11, on: { $0 }), .text)
        XCTAssertEqual(playback.phase(spec(["at": .double(0)]), at: 11, media: 11, on: { $0 }), .text)
        XCTAssertEqual(playback.phase(nil, at: 11, media: 11, on: { $0 }), .text)
        XCTAssertEqual(playback.phase(spec(["at": .double(11), "duration": .double(0)]), at: 11, media: 11, on: { $0 }), .text)
    }

    func testOnlySeparateDigitsRoll() {
        func found(_ text: String, _ pictures: [Range<Int>] = []) -> [[Int]] {
            TextRollModel.digits(in: text, outside: pictures).map { [$0.value, $0.byte, $0.unit] }
        }
        XCTAssertEqual(found("$1,2"), [[1, 1, 1], [2, 3, 3]])
        XCTAssertEqual(found("👋 7"), [[7, 5, 3]])
        XCTAssertEqual(found("1\u{fe0f}\u{20e3}3"), [[3, 7, 3]])
        XCTAssertEqual(found("45", [0..<1]), [[5, 1, 1]])
        XCTAssertEqual(found("٣ x"), [])
    }

    func testPlanBuildsStillSlicesRespectsUnitExclusionsAndTriggerReplaysOnReset() throws {
        let plan = try XCTUnwrap(TextRollModel.plan(in: "$1\u{fe0f}\u{20e3}23!", outsideUnits: [0..<1], turns: 1))
        XCTAssertEqual(plan.digits.map { [$0.digit.value, $0.digit.unit, $0.steps] }, [[2, 4, 2], [3, 5, 13]])
        XCTAssertEqual(plan.still.map(\.units), [0..<4, 6..<7])
        XCTAssertNil(TextRollModel.plan(in: "1\u{fe0f}\u{20e3}", turns: 1))
        XCTAssertEqual(TextRollModel.visibleSteps(at: 0.5, steps: 5), 2...3)
        XCTAssertEqual(TextRollModel.progressSamples(duration: 0.5, curve: .named("linear")).first, 0)
        XCTAssertEqual(TextRollModel.progressSamples(duration: 0.5, curve: .named("linear")).last, 1)
        var playback = TextRollPlayback()
        let active = spec(["at": .double(10), "delay": .double(0.5)])
        XCTAssertEqual(playback.trigger(spec(["pending": .bool(true)]), media: 10), .pending)
        XCTAssertEqual(playback.trigger(active, media: 10), .play(start: 10.5))
        XCTAssertEqual(playback.trigger(active, media: 11), .keep)
        playback.reset()
        XCTAssertEqual(playback.trigger(active, media: 11), .play(start: 10.5))
        XCTAssertEqual(playback.trigger(spec(["at": .double(2)]), media: 11), .text)
    }
}
