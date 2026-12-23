import XCTest
@testable import LoomUI

final class PieChartSectionPlanTests: XCTestCase {
    func testGradientAndBrightnessAndParticles() {
        XCTAssertEqual(PieChartSectionPlan.gradientLocations, [0.5, 0.65, 0.75, 0.85, 1])
        XCTAssertEqual(PieChartSectionPlan.darkenedBrightness(1.0), 0.96, accuracy: 1e-6)
        XCTAssertEqual(PieChartSectionPlan.darkenedBrightness(0.5), 0.48, accuracy: 1e-6)
        XCTAssertEqual(PieChartSectionPlan.darkenedBrightness(-0.2), 0)
        XCTAssertEqual(PieChartSectionPlan.darkenedBrightness(1.5), 1)

        XCTAssertEqual(PieChartSectionPlan.replicatorAngle(instances: 8), .pi / 4, accuracy: 1e-6)
        XCTAssertEqual(PieChartSectionPlan.replicatorAngle(instances: 0), 0)
        XCTAssertEqual(PieChartSectionPlan.particleScale(0), 1)
        XCTAssertEqual(PieChartSectionPlan.particleScale(2), 2)
        XCTAssertEqual(PieChartSectionPlan.particleSize(pixelWidth: 40, pixelHeight: 20, imageScale: 2), CGSize(width: 20, height: 10))
        XCTAssertEqual(PieChartSectionPlan.particleSize(pixelWidth: 40, pixelHeight: 20, imageScale: 0.5), CGSize(width: 40, height: 20))
    }

    func testTooltipTotalAndTextMetrics() {
        let tooltip = PieChartSectionPlan.tooltipMetrics(labelSize: CGSize(width: 41, height: 15))
        XCTAssertEqual(tooltip.size, CGSize(width: 57, height: 25))
        XCTAssertEqual(tooltip.textPosition, CGPoint(x: 8, y: 5))
        XCTAssertEqual(tooltip.materialSize, CGSize(width: 77, height: 35))
        XCTAssertEqual(tooltip.materialOrigin, CGPoint(x: -10, y: -5))

        XCTAssertEqual(PieChartSectionPlan.totalLimit(for: CGSize(width: 100, height: 200)), 40, accuracy: 1e-6)
        XCTAssertEqual(
            PieChartSectionPlan.totalFrame(containerSize: CGSize(width: 100, height: 100), counterSize: CGSize(width: 31, height: 19)),
            CGRect(x: 35, y: 41, width: 31, height: 19)
        )
        XCTAssertEqual(PieChartSectionPlan.lineSpacing(lineHeight: 20), 2)
        XCTAssertEqual(PieChartSectionPlan.fontCacheLimit, 64)
        XCTAssertEqual(PieChartSectionPlan.labelCacheLimit, 256)
    }
}
