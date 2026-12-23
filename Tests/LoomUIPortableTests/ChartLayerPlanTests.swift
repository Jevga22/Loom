import XCTest
@testable import LoomUI

final class ChartLayerPlanTests: XCTestCase {
    func testZoomTypeAndLeadingInterval() {
        XCTAssertFalse(LoomChartLayerPlan.isEffectivelyZoomed(optionsZoomed: false, hasPieZoom: false))
        XCTAssertTrue(LoomChartLayerPlan.isEffectivelyZoomed(optionsZoomed: true, hasPieZoom: false))
        XCTAssertTrue(LoomChartLayerPlan.isEffectivelyZoomed(optionsZoomed: false, hasPieZoom: true))
        XCTAssertEqual(LoomChartLayerPlan.effectiveType(hasPieZoom: true, isGlassFill: false, chartType: .line), .pie)
        XCTAssertEqual(LoomChartLayerPlan.effectiveType(hasPieZoom: false, isGlassFill: true, chartType: .line), .area)
        XCTAssertEqual(LoomChartLayerPlan.effectiveType(hasPieZoom: false, isGlassFill: true, chartType: .bars), .bars)
        XCTAssertEqual(LoomChartLayerPlan.leadingInterval(usesTrailingBuckets: true, stepInterval: 86_400), 86_400)
        XCTAssertEqual(LoomChartLayerPlan.leadingInterval(usesTrailingBuckets: false, stepInterval: 86_400), 0)
    }
}
