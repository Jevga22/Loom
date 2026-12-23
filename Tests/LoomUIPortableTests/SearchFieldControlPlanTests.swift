import XCTest
import LoomCore
@testable import LoomUI

final class SearchFieldControlPlanTests: XCTestCase {
    func testInsetsBorderAndSubmitRules() {
        XCTAssertEqual(LoomSearchFieldControlPlan.defaultImageScale, 2)
        XCTAssertNil(LoomSearchFieldControlPlan.bareInsets(stripWheel: false, leading: 6, trailing: 8))
        let insets = LoomSearchFieldControlPlan.bareInsets(stripWheel: true, leading: 6, trailing: 8)
        XCTAssertEqual(insets, LoomSearchFieldLayout.BareInsets(left: 6, right: 8))
        XCTAssertEqual(LoomSearchFieldControlPlan.displayedBorderWidth(width: 2, hasColor: true), 2)
        XCTAssertEqual(LoomSearchFieldControlPlan.displayedBorderWidth(width: 2, hasColor: false), 0)
        XCTAssertTrue(LoomSearchFieldControlPlan.shouldSubmit(submits: true, isSubmitCommand: true, hasHandler: true))
        XCTAssertFalse(LoomSearchFieldControlPlan.shouldSubmit(submits: false, isSubmitCommand: true, hasHandler: true))
        XCTAssertFalse(LoomSearchFieldControlPlan.shouldSubmit(submits: true, isSubmitCommand: false, hasHandler: true))
        XCTAssertFalse(LoomSearchFieldControlPlan.shouldSubmit(submits: true, isSubmitCommand: true, hasHandler: false))
        XCTAssertTrue(LoomSearchFieldControlPlan.shouldClearQueryOnStateChange(isNone: true))
        XCTAssertFalse(LoomSearchFieldControlPlan.shouldClearQueryOnStateChange(isNone: false))
        XCTAssertTrue(LoomSearchFieldControlPlan.shouldReportFocus(isFocusState: true))
        XCTAssertFalse(LoomSearchFieldControlPlan.shouldReportFocus(isFocusState: false))
    }
}
