import XCTest
import LoomGeometry
@testable import LoomUI

final class CheckboxMotionPlanTests: XCTestCase {
    func testHiddenTransformScalesAroundPivot() {
        let centered = LoomCheckboxMotionPlan.hiddenTransform(pivot: .zero)
        XCTAssertEqual(centered.m11, 0.2, accuracy: 1e-9)
        XCTAssertEqual(centered.m22, 0.2, accuracy: 1e-9)
        XCTAssertEqual(centered.m33, 1, accuracy: 1e-9)
        XCTAssertEqual(centered.m41, 0, accuracy: 1e-9)
        XCTAssertEqual(centered.m42, 0, accuracy: 1e-9)

        let shifted = LoomCheckboxMotionPlan.hiddenTransform(pivot: CGPoint(x: 10, y: -5))
        XCTAssertEqual(shifted.m11, 0.2, accuracy: 1e-9)
        XCTAssertEqual(shifted.m22, 0.2, accuracy: 1e-9)
        XCTAssertEqual(shifted.m41, 8, accuracy: 1e-9)
        XCTAssertEqual(shifted.m42, -4, accuracy: 1e-9)
    }

    func testPivotSnapsDownToBackingPixelGrid() {
        let odd = LoomCheckboxMotionPlan.pivot(imageSize: CGSize(width: 21, height: 19), scale: 2)
        XCTAssertEqual(odd.x, 0, accuracy: 1e-9)
        XCTAssertEqual(odd.y, 0, accuracy: 1e-9)

        let fractional = LoomCheckboxMotionPlan.pivot(imageSize: CGSize(width: 20.5, height: 20.5), scale: 2)
        XCTAssertEqual(fractional.x, -0.25, accuracy: 1e-9)
        XCTAssertEqual(fractional.y, -0.25, accuracy: 1e-9)

        XCTAssertEqual(LoomCheckboxMotionPlan.pivot(imageSize: CGSize(width: 20, height: 20), scale: 0), .zero)
        XCTAssertEqual(LoomCheckboxMotionPlan.pivot(imageSize: CGSize(width: CGFloat.nan, height: 20), scale: 2), .zero)
    }

    func testSpringSpeedAndCacheThreshold() {
        XCTAssertEqual(LoomCheckboxMotionPlan.springSpeed(settlingDuration: 0.6), 2, accuracy: 1e-6)
        XCTAssertEqual(LoomCheckboxMotionPlan.springSpeed(settlingDuration: 0), 1, accuracy: 1e-6)
        XCTAssertFalse(LoomCheckboxMotionPlan.shouldResetCache(currentCount: 15))
        XCTAssertTrue(LoomCheckboxMotionPlan.shouldResetCache(currentCount: 16))
    }
}
