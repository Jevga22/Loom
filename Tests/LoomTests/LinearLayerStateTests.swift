import XCTest
import LoomCore

final class LinearLayerStateTests: XCTestCase {
    func testPositionAndBoundsChangeIndependently() {
        var state = LoomLinearLayerState()
        func place(_ frame: CGRect, position: Bool, bounds: Bool) {
            let changes = state.place(frame)
            XCTAssertEqual(changes.position, position)
            XCTAssertEqual(changes.bounds, bounds)
            XCTAssertEqual(state.frame, frame)
        }
        place(.zero, position: false, bounds: false)
        place(CGRect(x: 4, y: 1, width: 10, height: 2), position: true, bounds: true)
        place(CGRect(x: 4, y: 1, width: 10, height: 2), position: false, bounds: false)
        place(CGRect(x: 4, y: 1, width: 12.5, height: 2), position: false, bounds: true)
        place(CGRect(x: -3, y: 1.5, width: 12.5, height: 2), position: true, bounds: false)
    }

    func testScrubberImageChangesSizeWithoutResettingItsPosition() {
        var state = LoomLinearLayerState()
        let frame = CGRect(x: 11, y: -4, width: 5, height: 5)
        _ = state.place(frame)
        let bounds = LoomLinearLayerState.imageBounds(width: 17, height: 23, scale: 2)
        XCTAssertEqual(bounds, CGRect(x: 0, y: 0, width: 8.5, height: 11.5))
        XCTAssertEqual(state.frame, frame)
        state.didShowImage(size: bounds.size)
        let displayed = CGRect(origin: frame.origin, size: bounds.size)
        XCTAssertEqual(state.frame, displayed)
        let same = state.place(displayed)
        XCTAssertFalse(same.position)
        XCTAssertFalse(same.bounds)
        XCTAssertTrue(state.place(frame).bounds)
        XCTAssertEqual(LoomLinearLayerState.imageBounds(width: 17, height: 23, scale: 0.5).size, CGSize(width: 17, height: 23))
    }

    func testRadiusChangesAreIndependentOfPlacement() {
        var state = LoomLinearLayerState()
        XCTAssertFalse(state.round(0))
        XCTAssertTrue(state.round(3.5))
        _ = state.place(CGRect(x: 2, y: 0, width: 30, height: 7))
        XCTAssertFalse(state.round(3.5))
        XCTAssertEqual(state.radius, 3.5)
        XCTAssertTrue(state.round(0))
    }

    func testSlideKeepsNamedAndBezierCurvesButUsesLinearTimingForSprings() {
        func timing(_ kind: LoomCurve.Kind) -> LoomTiming {
            LoomLinearLayerState.slideTiming(LoomCurve(kind: kind, duration: 1, delay: 0.5))
        }
        XCTAssertEqual(LoomLinearLayerState.slideDuration, 0.2)
        XCTAssertEqual(timing(.timing("easeOut")), .named("easeOut"))
        XCTAssertEqual(timing(.bezier(0.1, 0, 0.8, 1)), .bezier(0.1, 0, 0.8, 1))
        XCTAssertEqual(timing(.spring(mass: 1, stiffness: 80, damping: 7)), .named("linear"))
    }
}
