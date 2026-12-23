import XCTest
@testable import LoomUI

final class LazyTextFindPlanTests: XCTestCase {
    func testDeadlineAndSearchMatch() {
        XCTAssertEqual(LoomLazyTextFindPlan.defaultBatchRows, 8)
        XCTAssertEqual(LoomLazyTextFindPlan.rowBudgetSeconds, 0.008, accuracy: 1e-9)
        XCTAssertEqual(LoomLazyTextFindPlan.maxProjectedElements, 2048)
        XCTAssertFalse(LoomLazyTextFindPlan.shouldStopForDeadline(processed: 0, first: 0, now: 10, deadline: 5))
        XCTAssertTrue(LoomLazyTextFindPlan.shouldStopForDeadline(processed: 1, first: 0, now: 5, deadline: 5))
        XCTAssertFalse(LoomLazyTextFindPlan.shouldStopForDeadline(processed: 1, first: 0, now: 4.9, deadline: 5))
        let a = UUID()
        let b = UUID()
        XCTAssertTrue(LoomLazyTextFindPlan.matchesSearch(searchID: a, requestedID: a))
        XCTAssertFalse(LoomLazyTextFindPlan.matchesSearch(searchID: a, requestedID: b))
    }
}
