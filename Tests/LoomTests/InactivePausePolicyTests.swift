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

    func testInactiveLayerVisit() {
        XCTAssertEqual(LoomInactivePausePolicy.visit(hasAnimations: false, speed: 0, alreadyPaused: true, repeatsForever: true), .descend)
        XCTAssertEqual(LoomInactivePausePolicy.visit(hasAnimations: true, speed: 0, alreadyPaused: true, repeatsForever: true), .skip)
        XCTAssertEqual(LoomInactivePausePolicy.visit(hasAnimations: true, speed: 0, alreadyPaused: false, repeatsForever: true), .descend)
        XCTAssertEqual(LoomInactivePausePolicy.visit(hasAnimations: true, speed: 1, alreadyPaused: false, repeatsForever: true), .pause)
        XCTAssertEqual(LoomInactivePausePolicy.visit(hasAnimations: true, speed: -1, alreadyPaused: true, repeatsForever: true), .pause)
        XCTAssertEqual(LoomInactivePausePolicy.visit(hasAnimations: true, speed: 1, alreadyPaused: false, repeatsForever: false), .descend)
    }

    func testInactiveLayerVisitUsesOnlyRelevantInputs() {
        func unexpectedSpeed() -> Float {
            XCTFail("Unexpected speed lookup")
            return 0
        }
        func unexpectedLookup() -> Bool {
            XCTFail("Unexpected animation or membership lookup")
            return false
        }
        XCTAssertEqual(LoomInactivePausePolicy.visit(hasAnimations: false, speed: unexpectedSpeed(), alreadyPaused: unexpectedLookup(), repeatsForever: unexpectedLookup()), .descend)
        XCTAssertEqual(LoomInactivePausePolicy.visit(hasAnimations: true, speed: 0, alreadyPaused: true, repeatsForever: unexpectedLookup()), .skip)
        XCTAssertEqual(LoomInactivePausePolicy.visit(hasAnimations: true, speed: 1, alreadyPaused: unexpectedLookup(), repeatsForever: true), .pause)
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
