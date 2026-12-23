import XCTest
import LoomGeometry
@testable import LoomUI

final class ChartPreviewSizePlanTests: XCTestCase {
    func testSizingBoundsAndCornerStyle() {
        let pixels = LoomChartPreviewSizePlan.pixelSize(size: CGSize(width: 100, height: 50), scale: 2)
        XCTAssertEqual(pixels, CGSize(width: 200, height: 100))
        XCTAssertTrue(LoomChartPreviewSizePlan.isValidPreviewSize(width: 200, height: 100))
        XCTAssertFalse(LoomChartPreviewSizePlan.isValidPreviewSize(width: 0, height: 100))
        XCTAssertFalse(LoomChartPreviewSizePlan.isValidPreviewSize(width: 16_385, height: 100))
        XCTAssertFalse(LoomChartPreviewSizePlan.isValidPreviewSize(width: CGFloat.infinity, height: 100))
        XCTAssertTrue(LoomChartPreviewSizePlan.usesSharpCorners(isStep: true))
        XCTAssertFalse(LoomChartPreviewSizePlan.usesSharpCorners(isStep: false))
        let dims = LoomChartPreviewSizePlan.bitmapDimensions(width: 10.1, height: 20.9)
        XCTAssertEqual(dims.width, 11)
        XCTAssertEqual(dims.height, 21)
    }
}
