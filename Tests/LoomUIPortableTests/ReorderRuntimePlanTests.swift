import XCTest
import LoomGeometry
@testable import LoomUI

final class ReorderRuntimePlanTests: XCTestCase {
    func testOffsetsAndDurations() {
        XCTAssertEqual(LoomReorderRuntimePlan.dropDuration, 0.25)
        XCTAssertEqual(LoomReorderRuntimePlan.cornersDuration, 0.18)
        XCTAssertEqual(LoomReorderRuntimePlan.slideDuration, 0.25)
        XCTAssertEqual(LoomReorderRuntimePlan.stripSlideDuration, 0.2)
        XCTAssertTrue(LoomReorderRuntimePlan.shouldStartLift(isDragging: false, isLanding: false))
        XCTAssertFalse(LoomReorderRuntimePlan.shouldStartLift(isDragging: true, isLanding: false))
        XCTAssertFalse(LoomReorderRuntimePlan.shouldStartLift(isDragging: false, isLanding: true))
    }
}
