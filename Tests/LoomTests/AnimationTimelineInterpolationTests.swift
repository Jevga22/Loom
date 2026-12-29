@testable import LoomCoreAnimation
import XCTest

final class AnimationTimelineInterpolationTests: XCTestCase {
    private let linear = LoomAnimationTiming(kind: .timing("linear"), duration: 1, delay: 0)

    func testSpringFirstPeakOvershootsPositionAndClampsOpacity() {
        let timeline = LoomAnimationTimeline()
        let layer = timeline.makeLayer(.init(opacity: 0))
        let spring = LoomAnimationTiming(kind: .spring(mass: 1, stiffness: 25, damping: 6), duration: 2, delay: 0)
        timeline.commit(at: 0) {
            $0.set(layer, .positionX, to: 1, timing: spring)
            $0.set(layer, .opacity, to: 1, timing: spring)
        }
        timeline.advance(to: .pi / 4)
        XCTAssertEqual(layer.presentation.positionX, 1.094780224842155, accuracy: 1e-12)
        XCTAssertEqual(layer.presentation.opacity, 1)
        timeline.advance(to: 2)
        XCTAssertEqual(layer.presentation, LoomLayerState(positionX: 1))
        XCTAssertFalse(timeline.hasAnimations)
    }

    func testInvalidSpringParametersDoNotCancelActiveMotion() {
        let timeline = LoomAnimationTimeline()
        let layer = timeline.makeLayer()
        var results: [Bool] = []
        timeline.commit(at: 0) { $0.set(layer, .positionX, to: 8, timing: linear) }
        let invalid: [LoomAnimationTiming] = [
            .spring(response: 0.5, bounce: .infinity), .spring(response: .nan, bounce: 0),
            .spring(response: 0.5, bounce: 0, delay: -.infinity)
        ]
        for timing in invalid {
            timeline.commit(at: 0.25) {
                $0.set(layer, .positionX, to: 9, timing: timing) { results.append($0) }
            }
            XCTAssertEqual(layer.model.positionX, 8)
            XCTAssertEqual(layer.presentation.positionX, 2)
        }
        XCTAssertEqual(results, [false, false, false])
        timeline.advance(to: 1)
        XCTAssertEqual(layer.presentation.positionX, 8)
    }
}
