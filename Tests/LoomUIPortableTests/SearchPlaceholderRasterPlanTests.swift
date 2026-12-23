import Foundation
import XCTest
@testable import LoomUI

final class SearchPlaceholderRasterPlanTests: XCTestCase {
    func testFractionalFontMetricsKeepPaddingAndLiftAfterRounding() {
        let plan = LoomSearchPlaceholderRasterPlan(lineWidth: 12.2, lineHeight: 17.4, baselineLift: -0.5)

        XCTAssertEqual(plan.size, CGSize(width: 17, height: 18))
        XCTAssertEqual(plan.textOrigin, CGPoint(x: 2, y: 12.5))
        let pixels = plan.pixelSize(scale: 1.5)
        XCTAssertEqual(pixels?.width, 26)
        XCTAssertEqual(pixels?.height, 27)
    }

    func testEmptyLineKeepsPaddingAtBackingScale() {
        let plan = LoomSearchPlaceholderRasterPlan(lineWidth: 0, lineHeight: 13, baselineLift: 0)

        XCTAssertEqual(plan.size, CGSize(width: 4, height: 13))
        XCTAssertEqual(plan.textOrigin, CGPoint(x: 2, y: 11))
        XCTAssertEqual(plan.pixelSize(scale: 2)?.width, 8)
        XCTAssertEqual(plan.pixelSize(scale: 2)?.height, 26)
    }

    func testUnusablePixelDimensionsHaveNoRaster() {
        let plan = LoomSearchPlaceholderRasterPlan(lineWidth: 12, lineHeight: 16, baselineLift: 0)

        XCTAssertNil(plan.pixelSize(scale: 0.01))
        XCTAssertNil(plan.pixelSize(scale: 1e9))
        XCTAssertNil(plan.pixelSize(scale: .infinity))
        XCTAssertNil(plan.pixelSize(scale: .greatestFiniteMagnitude))
    }
}
