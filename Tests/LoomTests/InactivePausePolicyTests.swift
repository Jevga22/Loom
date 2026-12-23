import LoomCoreAnimation
import XCTest

final class InactivePausePolicyTests: XCTestCase {
    func testRepeatsForeverAndStalledAnimationRules() {
        XCTAssertTrue(LoomInactivePausePolicy.repeatsForever(repeatCount: .infinity, repeatDuration: 0))
        XCTAssertTrue(LoomInactivePausePolicy.repeatsForever(repeatCount: 0, repeatDuration: .infinity))
        XCTAssertTrue(LoomInactivePausePolicy.repeatsForever(repeatCount: 1_000, repeatDuration: 0))
        XCTAssertFalse(LoomInactivePausePolicy.repeatsForever(repeatCount: 999, repeatDuration: 10))

        XCTAssertFalse(LoomInactivePausePolicy.isStalledAnimation(repeatsForever: true, isRemovedOnCompletion: true, key: "appear.1"))
        XCTAssertTrue(LoomInactivePausePolicy.isStalledAnimation(repeatsForever: false, isRemovedOnCompletion: true, key: "opacity"))
        XCTAssertTrue(LoomInactivePausePolicy.isStalledAnimation(repeatsForever: false, isRemovedOnCompletion: false, key: "appear.fade"))
        XCTAssertTrue(LoomInactivePausePolicy.isStalledAnimation(repeatsForever: false, isRemovedOnCompletion: false, key: "retire.row"))
        XCTAssertFalse(LoomInactivePausePolicy.isStalledAnimation(repeatsForever: false, isRemovedOnCompletion: false, key: "custom"))
    }

    func testSpeedBeginTimeAndMarkWrap() {
        XCTAssertEqual(LoomInactivePausePolicy.restoredSpeed(nil), 1)
        XCTAssertEqual(LoomInactivePausePolicy.restoredSpeed(0), 1)
        XCTAssertEqual(LoomInactivePausePolicy.restoredSpeed(2.5), 2.5)

        XCTAssertEqual(LoomInactivePausePolicy.resumedBeginTime(now: 100, pausedOffset: 20, speed: 2), 90, accuracy: 1e-9)
        XCTAssertEqual(LoomInactivePausePolicy.nextMark(after: 0), 1)
        XCTAssertEqual(LoomInactivePausePolicy.nextMark(after: 41), 42)
        XCTAssertEqual(LoomInactivePausePolicy.nextMark(after: UInt32.max), 1)
    }
}
