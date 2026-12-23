import XCTest
import LoomCore
@testable import LoomUI

final class ChartPreviewHandlePlanTests: XCTestCase {
    func testFractionalScaleRoundsRasterUpAndKeepsHandleSize() throws {
        var key: ChartPreviewHandleKey<String>?
        let size = CGSize(width: 10.2, height: 40.1)
        let plan = try XCTUnwrap(ChartPreviewHandlePlan(replacing: &key, size: size, style: .glassFill,
                                                       themeIdentity: 1, isDark: true, contentsScale: 1.25, space: "p3"))

        XCTAssertEqual(plan.scale, 1.25)
        XCTAssertEqual(plan.pixelWidth, 26)
        XCTAssertEqual(plan.pixelHeight, 63)
        XCTAssertEqual(plan.canvasFrame, CGRect(x: 0, y: 0, width: 20.8, height: 50.4))
        XCTAssertEqual(plan.shapeFrame, CGRect(origin: CGPoint(x: 5, y: 5), size: size))
        XCTAssertTrue(plan.usesPaletteFill)
        XCTAssertTrue(plan.appearance.usesLightBorder)
        XCTAssertEqual(plan.appearance.shadowOpacity, 0.35)
    }

    func testNormalizedScaleReusesRasterUntilAnInputChanges() throws {
        var key: ChartPreviewHandleKey<String>?
        let size = CGSize(width: 10, height: 40)

        func plan(size: CGSize, style: ChartVisualStyle = .classic, theme: Int = 1,
                  scale: CGFloat = 1, space: String = "srgb") -> ChartPreviewHandlePlan? {
            ChartPreviewHandlePlan(replacing: &key, size: size, style: style, themeIdentity: theme,
                                   isDark: theme == 2, contentsScale: scale, space: space)
        }

        let classic = try XCTUnwrap(plan(size: size, scale: 0.5))
        XCTAssertEqual(classic.scale, 1)
        XCTAssertFalse(classic.usesPaletteFill)
        XCTAssertEqual(classic.appearance.cornerRadius, 1)
        XCTAssertNil(plan(size: size))

        let taller = CGSize(width: 10, height: 41)
        XCTAssertNotNil(plan(size: taller))
        XCTAssertNotNil(plan(size: taller, style: .glass))
        XCTAssertNotNil(plan(size: taller, style: .glassFill))
        XCTAssertNotNil(plan(size: taller, style: .glassFill, theme: 2))
        XCTAssertNotNil(plan(size: taller, style: .glassFill, theme: 2, scale: 1.25))
        XCTAssertNotNil(plan(size: taller, style: .glassFill, theme: 2, scale: 1.25, space: "p3"))
        XCTAssertNil(plan(size: taller, style: .glassFill, theme: 2, scale: 1.25, space: "p3"))

        key = nil
        XCTAssertNotNil(plan(size: taller, style: .glassFill, theme: 2, scale: 1.25, space: "p3"))
    }
}
