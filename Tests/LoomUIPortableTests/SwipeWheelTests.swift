import LoomCore
import XCTest
@testable import LoomUI

final class SwipeWheelTests: XCTestCase {
    private typealias Wheel = LoomSwipeWheel<Int>

    func testATrackedSwipeAddsUpAndSwallowsItsMomentum() {
        var wheel = Wheel()
        XCTAssertNil(wheel.track(.changed, dx: 5, needsHorizontal: false))
        XCTAssertEqual(wheel.begin(dx: 4, needsHorizontal: false), 4)
        XCTAssertEqual(wheel.track(.changed, dx: 5, needsHorizontal: false), .update(9))
        XCTAssertEqual(wheel.track(.stationary, dx: 0, needsHorizontal: false), .report)
        XCTAssertEqual(wheel.track(.mayBegin, dx: 0, needsHorizontal: false), .ignore)
        XCTAssertEqual(wheel.track(.ended, dx: 2, needsHorizontal: false), .end(translation: 11, updates: true, cancelled: false, consumes: true))
        XCTAssertFalse(wheel.isTracking)
        XCTAssertTrue(wheel.consumesMomentum(.changed))
        XCTAssertTrue(wheel.consumesMomentum(.ended))
        XCTAssertFalse(wheel.consumesMomentum(.changed))
    }

    func testACancelledSwipeIgnoresTheLastDelta() {
        var wheel = Wheel()
        _ = wheel.begin(dx: 4, needsHorizontal: false)
        XCTAssertEqual(wheel.track(.cancelled, dx: 9, needsHorizontal: false), .end(translation: 4, updates: false, cancelled: true, consumes: true))
    }

    func testAHorizontalOnlyHostSkipsTheFirstChangeAndKeepsTheEnd() {
        var wheel = Wheel()
        XCTAssertNil(wheel.begin(dx: 6, needsHorizontal: true))
        XCTAssertEqual(wheel.track(.changed, dx: 5, needsHorizontal: true), .update(0))
        XCTAssertEqual(wheel.track(.changed, dx: 5, needsHorizontal: true), .update(5))
        XCTAssertEqual(wheel.track(.cancelled, dx: 5, needsHorizontal: true), .end(translation: 5, updates: false, cancelled: false, consumes: false))
        XCTAssertFalse(wheel.consumesMomentum(.changed))
    }

    func testAHeldEventIsReleasedOnce() {
        var wheel = Wheel()
        XCTAssertNil(wheel.release())
        wheel.hold(7)
        XCTAssertFalse(wheel.consumesMomentum(.changed))
        XCTAssertEqual(wheel.release(), 7)
        XCTAssertNil(wheel.release())
    }

    func testDirectionNeedsAMostlyHorizontalMove() {
        XCTAssertEqual(Wheel.direction(dx: 3, dy: 1, phase: .began), 1)
        XCTAssertEqual(Wheel.direction(dx: -3, dy: 1, phase: .changed), -1)
        XCTAssertNil(Wheel.direction(dx: 3, dy: 3, phase: .changed))
        XCTAssertNil(Wheel.direction(dx: 3, dy: 0, phase: .ended))
        XCTAssertTrue(Wheel.isVertical(dx: 3, dy: -3))
        XCTAssertFalse(Wheel.isVertical(dx: 0, dy: 0))
        XCTAssertTrue(Wheel.canStart(dx: 0, dy: 5, needsHorizontal: false))
        XCTAssertFalse(Wheel.canStart(dx: 2, dy: 1, needsHorizontal: true))
        XCTAssertTrue(Wheel.canStart(dx: 2, dy: 0, needsHorizontal: true))
    }
}
