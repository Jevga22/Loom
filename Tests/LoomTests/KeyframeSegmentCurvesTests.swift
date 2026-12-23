@testable import LoomCore
import XCTest

final class KeyframeSegmentCurvesTests: XCTestCase {
    func testTrackOverridesAndLastSegmentFallback() throws {
        var frames = try XCTUnwrap(LoomKeyframes.parse(.record([
            "x": .list([.int(0), .int(10)]), "curves": .list([.string("linear"), .string("easeIn")])
        ])))
        frames.trackCurves["x"] = .named("easeOut")
        let plan = LoomSegmentCurves(frames) { $0 }
        XCTAssertEqual(plan.expanded(for: "x", values: 3), [.named("easeOut"), .named("easeOut")])
        XCTAssertEqual(plan.expanded(for: "y", values: 4), [.named("linear"), .named("easeIn"), .named("easeIn")])
        XCTAssertEqual(plan.expanded(for: nil, values: 2), [.named("linear")])
        let track = LoomKeyframeTrack([0, 10], in: frames, named: "x")
        XCTAssertGreaterThan(track.value(at: 0.5), 5)
        frames.curves = []
        XCTAssertEqual(LoomSegmentCurves(frames).expanded(for: nil, values: 1), [frames.timing])
    }

    func testEverySegmentKeepsItsOwnCurve() throws {
        let curves = [Value](repeating: .string("linear"), count: 99) + [.string("easeIn")]
        let frames = try XCTUnwrap(LoomKeyframes.parse(.record([
            "x": .list((0...100).map { .int($0) }), "curves": .list(curves)
        ])))
        XCTAssertEqual(frames.curves?.count, 100)
        XCTAssertEqual(frames.curves?.last, .named("easeIn"))
    }

    func testCurvesStopAtTheKeyframeLimit() throws {
        let frames = try XCTUnwrap(LoomKeyframes.parse(.record([
            "x": .list([.int(0), .int(1)]),
            "curves": .list([Value](repeating: .string("easeIn"), count: LoomKeyframes.maxFrames + 1))
        ])))
        XCTAssertEqual(frames.curves?.count, LoomKeyframes.maxFrames)
    }
}
