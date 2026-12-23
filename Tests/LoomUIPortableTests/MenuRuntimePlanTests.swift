import XCTest
@testable import LoomUI

final class MenuRuntimePlanTests: XCTestCase {
    func testHeightsAndTimings() {
        XCTAssertEqual(LoomMenuRuntimePlan.minWidth, 100)
        XCTAssertEqual(LoomMenuRuntimePlan.maxHeight(isClick: true), 600)
        XCTAssertEqual(LoomMenuRuntimePlan.maxHeight(isClick: false), 288)
        XCTAssertEqual(LoomMenuRuntimePlan.submenuDelay, 0.157)
        XCTAssertEqual(LoomMenuRuntimePlan.submenuCancelDelay, 0.1)
        XCTAssertEqual(LoomMenuRuntimePlan.searchReset, 0.3)
        XCTAssertEqual(LoomMenuRuntimePlan.hoverDelay, 0.5)
        XCTAssertTrue(LoomMenuRuntimePlan.shouldToggleScrolls(current: false, next: true))
        XCTAssertFalse(LoomMenuRuntimePlan.shouldToggleScrolls(current: true, next: true))
    }
}
