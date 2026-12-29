import XCTest
import CLoomBridge
@testable import LoomUI

final class ModalViewPlanTests: XCTestCase {
    func testModalRules() {
        XCTAssertEqual(LoomModalViewPlan.defaultCornerRadius, 20)
        XCTAssertEqual(LoomModalViewPlan.shadowBlurRadius, 20)
        XCTAssertEqual(LoomModalViewPlan.shadowAlpha, 0.3)
        XCTAssertEqual(LoomModalViewPlan.borderWidth(scale: 2), 0.5)
        XCTAssertTrue(loom_modal_presentation(false, false, false, false, true).stripBorder)
        XCTAssertTrue(loom_modal_presentation(false, true, false, false, false).stripBorder)
        XCTAssertFalse(loom_modal_presentation(false, false, false, false, false).stripBorder)
        XCTAssertTrue(loom_modal_presentation(false, false, false, false, false).acceptsChrome)
        XCTAssertTrue(loom_modal_presentation(false, false, true, false, false).acceptsContent)
        XCTAssertFalse(loom_modal_presentation(false, false, true, false, false).acceptsChrome)
        XCTAssertTrue(loom_modal_visibility(true, false, false, false).presented)
        XCTAssertFalse(loom_modal_visibility(true, true, false, false).presented)
        XCTAssertFalse(loom_modal_visibility(false, false, false, false).presented)
    }
}
