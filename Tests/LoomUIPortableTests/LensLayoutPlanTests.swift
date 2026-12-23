import XCTest
import LoomGeometry
@testable import LoomUI

final class LensLayoutPlanTests: XCTestCase {
    func testLayoutAndPortalDecisions() {
        XCTAssertEqual(LoomLensLayoutPlan.highlightMatrix.count, 20)
        XCTAssertEqual(LoomLensLayoutPlan.setterSelectorName(for: "sourceLayer"), "setSourceLayer:")
        let frame = CGRect(x: 12, y: 16, width: 120, height: 40)
        XCTAssertEqual(LoomLensLayoutPlan.restingCornerRadius(for: frame), 20)
        XCTAssertEqual(LoomLensLayoutPlan.restingChildBounds(for: frame), CGRect(x: 0, y: 0, width: 120, height: 40))
        XCTAssertEqual(LoomLensLayoutPlan.contentPortalIndex(sourceIndex: 0), 1)
        XCTAssertEqual(LoomLensLayoutPlan.contentPortalIndex(sourceIndex: 3), 4)
        XCTAssertEqual(LoomLensLayoutPlan.stalePortalIDs(existing: [1, 2, 3], active: [2, 4]), [1, 3])
        XCTAssertFalse(LoomLensLayoutPlan.hasSurface(hasSurfaceObject: false, hasMetal: false, progress: 1))
        XCTAssertFalse(LoomLensLayoutPlan.hasSurface(hasSurfaceObject: false, hasMetal: true, progress: 0))
        XCTAssertTrue(LoomLensLayoutPlan.hasSurface(hasSurfaceObject: false, hasMetal: true, progress: 0.1))
        XCTAssertTrue(LoomLensLayoutPlan.hasSurface(hasSurfaceObject: true, hasMetal: false, progress: 0))
    }
}
