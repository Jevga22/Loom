import XCTest
import LoomGeometry
@testable import LoomUI

final class PieChartLabelPlanTests: XCTestCase {
    func testAlignedOriginAndBaseline() {
        XCTAssertEqual(LoomPieChartLabelPlan.alignedOriginX(lineWidth: 24.4, centered: false), 0)
        XCTAssertEqual(LoomPieChartLabelPlan.alignedOriginX(lineWidth: 24.4, centered: true), 0.3, accuracy: 1e-6)
        XCTAssertEqual(LoomPieChartLabelPlan.baselineY(lineHeight: 16.8, spacing: 1.5), 13)
    }

    func testPixelSizeBoundsAndTotalRebuild() {
        XCTAssertNil(LoomPieChartLabelPlan.pixelSize(pointSize: .zero, scale: 2, sideLimit: 4096))
        XCTAssertNil(LoomPieChartLabelPlan.pixelSize(pointSize: CGSize(width: 3000, height: 20), scale: 2, sideLimit: 4096))
        let px = LoomPieChartLabelPlan.pixelSize(pointSize: CGSize(width: 12.2, height: 8.5), scale: 2, sideLimit: 4096)
        XCTAssertEqual(px?.width, 25)
        XCTAssertEqual(px?.height, 17)

        XCTAssertTrue(LoomPieChartLabelPlan.shouldRebuildTotal(currentText: nil, currentLimit: nil, nextText: "42", nextLimit: 80, hasBox: false))
        XCTAssertTrue(LoomPieChartLabelPlan.shouldRebuildTotal(currentText: "42", currentLimit: 80, nextText: "42", nextLimit: 80, hasBox: false))
        XCTAssertTrue(LoomPieChartLabelPlan.shouldRebuildTotal(currentText: "42", currentLimit: 80, nextText: "43", nextLimit: 80, hasBox: true))
        XCTAssertFalse(LoomPieChartLabelPlan.shouldRebuildTotal(currentText: "42", currentLimit: 80, nextText: "42", nextLimit: 80, hasBox: true))
    }
}
