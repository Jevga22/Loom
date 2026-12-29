import LoomCoreAnimation
import XCTest

final class CoreAnimationTests: XCTestCase {
    func testDelayedCopiesShareTheSameClock() {
        let frame = LoomAnimationTransaction(targetTime: 12.25)
        XCTAssertEqual(frame.elapsed(since: 10), 2.25)
        XCTAssertEqual(frame.elapsed(since: 10, replica: 3, delay: 0.5), 0.75)
        XCTAssertNil(LoomAnimationTransaction().elapsed(since: 0))
    }

    func testInvalidTracks() {
        XCTAssertFalse(LoomScalarTrack(.rotation, .tween(0, 1), duration: 0).isValid)
        XCTAssertFalse(LoomScalarTrack(.opacity, .keyframes([.init(0, 0), .init(0, 1), .init(1, 1)]), duration: 1).isValid)
    }
}
