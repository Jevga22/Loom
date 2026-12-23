import XCTest
@testable import LoomUI

final class ImageLoadPlanTests: XCTestCase {
    func testLoadAndMaskRules() {
        XCTAssertTrue(LoomImageLoadPlan.shouldAnimateLoad(animated: true, hasExistingContents: true))
        XCTAssertFalse(LoomImageLoadPlan.shouldAnimateLoad(animated: true, hasExistingContents: false))
        XCTAssertFalse(LoomImageLoadPlan.shouldAnimateLoad(animated: false, hasExistingContents: true))
        XCTAssertTrue(LoomImageLoadPlan.shouldDeliverLoad(currentGeneration: 3, expectedGeneration: 3))
        XCTAssertFalse(LoomImageLoadPlan.shouldDeliverLoad(currentGeneration: 4, expectedGeneration: 3))
        XCTAssertTrue(LoomImageLoadPlan.shouldResetCaptureMask(oldValue: false, newValue: true))
        XCTAssertFalse(LoomImageLoadPlan.shouldResetCaptureMask(oldValue: true, newValue: true))
    }
}
