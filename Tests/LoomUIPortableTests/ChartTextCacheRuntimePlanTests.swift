import XCTest
@testable import LoomUI

final class ChartTextCacheRuntimePlanTests: XCTestCase {
    func testLabelAndFontRules() {
        XCTAssertEqual(LoomChartTextCacheRuntimePlan.previewTintAlpha, 0.4)
        XCTAssertTrue(LoomChartTextCacheRuntimePlan.shouldRenderLabel("42"))
        XCTAssertFalse(LoomChartTextCacheRuntimePlan.shouldRenderLabel(""))
        XCTAssertTrue(LoomChartTextCacheRuntimePlan.shouldRoundFont(rounded: true))
        XCTAssertFalse(LoomChartTextCacheRuntimePlan.shouldRoundFont(rounded: false))
    }
}
