@testable import LoomCoreAnimation
import XCTest

final class AnimationTimelineSegmentTests: XCTestCase {
    private let linear = LoomAnimationTiming(kind: .timing("linear"), duration: 1, delay: 0)
    private let cube = StrokeKeyframes.Easing(x1: 1.0 / 3, y1: 0, x2: 2.0 / 3, y2: 0)!

    func testDelayedGlobalCurveSelectsIntervalBeforeLocalEasing() {
        let timeline = LoomAnimationTimeline()
        let layer = timeline.makeLayer()
        let timing = LoomAnimationTiming(kind: .bezier(0, 0, 0, 1), duration: 8, delay: 2)
        timeline.commit(at: 4) {
            $0.set(layer, .positionY, to: 32, timing: timing, keyframes: [
                .init(time: 0.25, value: 8), .init(time: 0.75, value: 24)
            ], segments: [.hold, .eased(cube), .linear])
        }
        timeline.advance(to: 6)
        XCTAssertEqual(layer.presentation.positionY, 0)
        timeline.advance(to: 7)
        XCTAssertEqual(layer.presentation.positionY, 10, accuracy: 1e-10)
        timeline.advance(to: 9.375)
        XCTAssertEqual(layer.presentation.positionY, 27, accuracy: 1e-10)
    }

    func testMalformedSegmentCountsCannotDisplaceActiveTrack() {
        let timeline = LoomAnimationTimeline()
        let layer = timeline.makeLayer()
        var results: [Bool] = []
        timeline.commit(at: 0) {
            $0.set(layer, .positionX, to: 64, timing: linear, segments: [.eased(cube)]) { results.append($0) }
        }
        for count in [0, 1, 3] {
            timeline.commit(at: 0.5) {
                $0.set(layer, .positionX, to: 99, timing: linear, keyframes: [.init(time: 0.5, value: 3)],
                       segments: Array(repeating: .hold, count: count)) { results.append($0) }
            }
        }
        XCTAssertEqual(results, [false, false, false])
        XCTAssertEqual(layer.model.positionX, 64)
        XCTAssertEqual(layer.presentation.positionX, 8, accuracy: 1e-12)
        timeline.advance(to: 1)
        XCTAssertEqual(results, [false, false, false, true])
    }
}
