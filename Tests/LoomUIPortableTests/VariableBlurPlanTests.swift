import XCTest
import LoomGeometry
@testable import LoomUI

final class VariableBlurPlanTests: XCTestCase {
    func testSizingClampingAndMaterialFlags() {
        let dims = LoomVariableBlurPlan.pixelDimensions(maskHeight: 10.2, scale: 2)
        XCTAssertEqual(dims.width, 2)
        XCTAssertEqual(dims.height, 21)
        XCTAssertEqual(LoomVariableBlurPlan.backdropScale(captureDensity: 1, scale: 2), 0.5, accuracy: 1e-9)
        XCTAssertEqual(LoomVariableBlurPlan.backdropScale(captureDensity: 2, scale: 1), 1, accuracy: 1e-9)
        XCTAssertEqual(LoomVariableBlurPlan.clampedEdgeSize(requested: 0, height: 40), 1)
        XCTAssertEqual(LoomVariableBlurPlan.clampedEdgeSize(requested: 80, height: 40), 40)
        XCTAssertEqual(LoomVariableBlurPlan.clampedRadius(requested: 30, limit: 20), 20)
        XCTAssertEqual(LoomVariableBlurPlan.clampedRadius(requested: -2, limit: 20), 0)
        XCTAssertTrue(LoomVariableBlurPlan.isVariableBlur(material: "variableBlur"))
        XCTAssertFalse(LoomVariableBlurPlan.isVariableBlur(material: "glass"))
        XCTAssertTrue(LoomVariableBlurPlan.isTopFade(fade: "top"))
        XCTAssertFalse(LoomVariableBlurPlan.isTopFade(fade: "bottom"))
        XCTAssertTrue(LoomVariableBlurPlan.shouldAnimateBounds(hasCurve: true, currentSize: CGSize(width: 10, height: 10)))
        XCTAssertFalse(LoomVariableBlurPlan.shouldAnimateBounds(hasCurve: true, currentSize: .zero))
    }
}
