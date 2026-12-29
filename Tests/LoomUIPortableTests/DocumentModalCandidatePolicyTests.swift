import CLoomBridge
import XCTest

final class DocumentModalCandidatePolicyTests: XCTestCase {
    func testRegionSelectionRunsOnlyWhenSourceViewIsAbsent() {
        XCTAssertTrue(loom_modal_source(false, false, true).selectRegion)
        XCTAssertFalse(loom_modal_source(false, true, true).selectRegion)
        XCTAssertFalse(loom_modal_source(false, false, false).selectRegion)
    }

    func testMorphContainerAndAppearDecisions() {
        XCTAssertTrue(loom_modal_source(false, false, false).restoreContainer)
        XCTAssertFalse(loom_modal_source(true, false, false).restoreContainer)
        XCTAssertTrue(loom_modal_visibility(true, false, false, false).presented)
        XCTAssertFalse(loom_modal_visibility(true, true, false, false).presented)
    }

    func testPostMorphHoldPrioritizesSourceViewThenRegion() {
        XCTAssertEqual(loom_modal_source(false, true, true).holdView, false)
        XCTAssertEqual(loom_modal_source(false, true, true).holdRegion, false)
        XCTAssertEqual(loom_modal_source(true, true, true).holdView, true)
        XCTAssertEqual(loom_modal_source(true, true, true).holdRegion, false)
        XCTAssertEqual(loom_modal_source(true, false, true).holdView, false)
        XCTAssertEqual(loom_modal_source(true, false, true).holdRegion, true)
        XCTAssertEqual(loom_modal_source(true, false, false).holdView, false)
        XCTAssertEqual(loom_modal_source(true, false, false).holdRegion, false)
    }
}
