import XCTest
import LoomGeometry
@testable import LoomUI

final class ChartTextCachePlanTests: XCTestCase {
    func testSizeAndScaleTenthsKeys() {
        XCTAssertEqual(LoomChartTextCachePlan.sizeTenths(size: 12.34, rounded: false), 123)
        XCTAssertEqual(LoomChartTextCachePlan.sizeTenths(size: 12.34, rounded: true), 10_123)
        XCTAssertEqual(LoomChartTextCachePlan.sizeTenths(size: CGFloat.nan, rounded: true), 10_000)

        XCTAssertEqual(LoomChartTextCachePlan.clampedScale(0.5), 1)
        XCTAssertEqual(LoomChartTextCachePlan.clampedScale(CGFloat.infinity), 1)
        XCTAssertEqual(LoomChartTextCachePlan.scaleTenths(scale: 2.04), 20)
        XCTAssertEqual(LoomChartTextCachePlan.scaleTenths(scale: 0.25), 10)
    }

    func testPixelDimensionsGuardsOverflowAndNonFinite() {
        let dims = LoomChartTextCachePlan.pixelDimensions(layoutSize: CGSize(width: 10.2, height: 5.1), scale: 2)
        XCTAssertEqual(dims?.width, 21)
        XCTAssertEqual(dims?.height, 11)

        XCTAssertNil(LoomChartTextCachePlan.pixelDimensions(layoutSize: CGSize(width: 0, height: 5), scale: 2))
        XCTAssertNil(LoomChartTextCachePlan.pixelDimensions(layoutSize: CGSize(width: CGFloat.infinity, height: 5), scale: 2))
        XCTAssertNil(LoomChartTextCachePlan.pixelDimensions(layoutSize: CGSize(width: CGFloat(Int.max) / 2, height: 5), scale: 2))
    }

    func testBaselineAndEvictionThreshold() {
        XCTAssertEqual(LoomChartTextCachePlan.baselineY(ascent: 11.2), 12.5, accuracy: 1e-9)
        XCTAssertEqual(LoomChartTextCachePlan.baselineY(ascent: CGFloat.nan), 0.5, accuracy: 1e-9)
        XCTAssertFalse(LoomChartTextCachePlan.shouldEvict(count: 1024))
        XCTAssertTrue(LoomChartTextCachePlan.shouldEvict(count: 1025))
    }
}
