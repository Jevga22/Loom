import XCTest
import LoomGeometry
@testable import LoomUI

final class ProgressControlPlanTests: XCTestCase {
    func testRingAndMorphRules() {
        XCTAssertEqual(LoomProgressControlPlan.cacheByteLimit, 4 << 20)
        XCTAssertEqual(LoomProgressControlPlan.cacheCountLimit, 256)
        XCTAssertTrue(LoomProgressControlPlan.shouldDrawRing(alpha: 0.5, cutout: false))
        XCTAssertFalse(LoomProgressControlPlan.shouldDrawRing(alpha: 0.5, cutout: true))
        XCTAssertFalse(LoomProgressControlPlan.shouldDrawRing(alpha: 0, cutout: false))
        XCTAssertTrue(LoomProgressControlPlan.isEmptyRingPart(alpha: 0, cutout: false, hasBadge: false))
        XCTAssertFalse(LoomProgressControlPlan.isEmptyRingPart(alpha: 0, cutout: false, hasBadge: true))
        XCTAssertEqual(LoomProgressControlPlan.clampedAlpha(1.5), 1)
        XCTAssertEqual(LoomProgressControlPlan.ringCenterY(diameter: 21, scale: 2), 10.5)
        XCTAssertTrue(LoomProgressControlPlan.shouldScaleAroundCenter(scale: 0.5))
        XCTAssertFalse(LoomProgressControlPlan.shouldScaleAroundCenter(scale: 1))
    }
}
