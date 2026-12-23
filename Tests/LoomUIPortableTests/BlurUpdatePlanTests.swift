import XCTest
@testable import LoomUI

final class BlurUpdatePlanTests: XCTestCase {
    func testClampAndTransitionRules() {
        XCTAssertEqual(LoomBlurUpdatePlan.clampedRadius(requested: -3, limit: 20), 0)
        XCTAssertEqual(LoomBlurUpdatePlan.clampedRadius(requested: 25, limit: 20), 20)
        XCTAssertEqual(LoomBlurUpdatePlan.clampedRadius(requested: 8, limit: 20), 8)
        XCTAssertFalse(LoomBlurUpdatePlan.shouldUpdate(target: 0, hasFilters: false))
        XCTAssertTrue(LoomBlurUpdatePlan.shouldUpdate(target: 4, hasFilters: false))
        XCTAssertTrue(LoomBlurUpdatePlan.shouldUpdate(target: 0, hasFilters: true))
        XCTAssertTrue(LoomBlurUpdatePlan.isUnchanged(hasFilters: true, current: 5, target: 5))
        XCTAssertFalse(LoomBlurUpdatePlan.isUnchanged(hasFilters: false, current: 0, target: 0))
        XCTAssertTrue(LoomBlurUpdatePlan.shouldRemoveBlur(target: 0, hasKeyframeAnimation: false))
        XCTAssertFalse(LoomBlurUpdatePlan.shouldRemoveBlur(target: 0, hasKeyframeAnimation: true))
        var animationChecked = false
        func checkAnimation() -> Bool {
            animationChecked = true
            return true
        }
        XCTAssertFalse(LoomBlurUpdatePlan.shouldRemoveBlur(target: 2, hasKeyframeAnimation: checkAnimation()))
        XCTAssertFalse(animationChecked)
        XCTAssertEqual(LoomBlurUpdatePlan.animationStart(hasFilters: true, shownRadius: 6), 6)
        var radiusRead = false
        func readRadius() -> CGFloat {
            radiusRead = true
            return 6
        }
        XCTAssertEqual(LoomBlurUpdatePlan.animationStart(hasFilters: false, shownRadius: readRadius()), 0)
        XCTAssertFalse(radiusRead)
    }
}
