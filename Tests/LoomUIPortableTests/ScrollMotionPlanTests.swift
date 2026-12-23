import XCTest
import LoomGeometry
@testable import LoomUI

final class ScrollMotionPlanTests: XCTestCase {
    func testScrollMotionPoliciesAndShortCircuit() {
        var activeChecks = 0
        func checkActive() -> Bool {
            activeChecks += 1
            return true
        }
        XCTAssertFalse(LoomScrollMotionPlan.shouldCancelActiveNavigation(animated: true, duration: 0.35, hasActiveNavigation: checkActive()))
        XCTAssertEqual(activeChecks, 0)
        XCTAssertTrue(LoomScrollMotionPlan.shouldCancelActiveNavigation(animated: false, duration: 0.35, hasActiveNavigation: checkActive()))
        XCTAssertEqual(activeChecks, 1)
        XCTAssertTrue(LoomScrollMotionPlan.shouldCancelActiveNavigation(animated: true, duration: 0, hasActiveNavigation: checkActive()))
        XCTAssertEqual(activeChecks, 2)

        XCTAssertTrue(LoomScrollMotionPlan.shouldInstallFlight(displacement: 12, remaining: 0.2))
        XCTAssertFalse(LoomScrollMotionPlan.shouldInstallFlight(displacement: 0, remaining: 0.2))
        XCTAssertFalse(LoomScrollMotionPlan.shouldInstallFlight(displacement: 12, remaining: 0))

        var residualCalls = 0
        func computeResidual() -> CGFloat {
            residualCalls += 1
            return 15
        }
        XCTAssertEqual(LoomScrollMotionPlan.resolvedVisibleOffsetY(scrollOffsetY: 100, hasActiveNavigation: false, residualOffsetY: computeResidual()), 100)
        XCTAssertEqual(residualCalls, 0)
        XCTAssertEqual(LoomScrollMotionPlan.resolvedVisibleOffsetY(scrollOffsetY: 100, hasActiveNavigation: true, residualOffsetY: computeResidual()), 115)
        XCTAssertEqual(residualCalls, 1)

        let fallbackRate: Int = LoomScrollMotionPlan.resolvedScreenRate(nil)
        XCTAssertEqual(fallbackRate, 60)
        let explicitRate: Int = LoomScrollMotionPlan.resolvedScreenRate(120)
        XCTAssertEqual(explicitRate, 120)
    }
}
