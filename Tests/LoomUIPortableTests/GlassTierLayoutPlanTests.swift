import XCTest
import LoomGeometry
@testable import LoomUI

final class GlassTierLayoutPlanTests: XCTestCase {
    func testBlendingInsertAndReorderIndices() {
        XCTAssertEqual(LoomGlassTierLayoutPlan.blendingInsertIndex(sublayerCount: 4, firstContentIndex: 2), 2)
        XCTAssertEqual(LoomGlassTierLayoutPlan.blendingInsertIndex(sublayerCount: 4, firstContentIndex: nil), 4)
        XCTAssertFalse(LoomGlassTierLayoutPlan.needsBlendingReorder(currentIndex: 1, expectedIndex: 2))
        XCTAssertTrue(LoomGlassTierLayoutPlan.needsBlendingReorder(currentIndex: 0, expectedIndex: 2))
        XCTAssertTrue(LoomGlassTierLayoutPlan.needsBlendingReorder(currentIndex: nil, expectedIndex: 0))
    }

    func testDeferredResizeMatchesSameHeightPositiveWidths() {
        XCTAssertTrue(LoomGlassTierLayoutPlan.shouldDeferResize(blends: true, currentSize: CGSize(width: 100, height: 40), nextSize: CGSize(width: 120, height: 40)))
        XCTAssertFalse(LoomGlassTierLayoutPlan.shouldDeferResize(blends: false, currentSize: CGSize(width: 100, height: 40), nextSize: CGSize(width: 120, height: 40)))
        XCTAssertFalse(LoomGlassTierLayoutPlan.shouldDeferResize(blends: true, currentSize: CGSize(width: 100, height: 40), nextSize: CGSize(width: 120, height: 50)))
        XCTAssertFalse(LoomGlassTierLayoutPlan.shouldDeferResize(blends: true, currentSize: CGSize(width: 0, height: 40), nextSize: CGSize(width: 120, height: 40)))
    }

    func testKeptBoundsAndMemberFit() {
        let kept = LoomGlassTierLayoutPlan.keptBounds(currentWidth: 120, nextWidth: 80, height: 40)
        XCTAssertEqual(kept, CGRect(x: 0, y: 0, width: 80, height: 40))
        XCTAssertTrue(LoomGlassTierLayoutPlan.allMembersFit(kept: kept, frames: [.null, CGRect(x: 10, y: 5, width: 60, height: 30)]))
        XCTAssertFalse(LoomGlassTierLayoutPlan.allMembersFit(kept: kept, frames: [CGRect(x: 10, y: 5, width: 80, height: 30)]))
    }

    func testTierAndPoolLimits() {
        XCTAssertTrue(LoomGlassTierLayoutPlan.canAllocateTier(existingCount: 2))
        XCTAssertFalse(LoomGlassTierLayoutPlan.canAllocateTier(existingCount: 3))
        XCTAssertTrue(LoomGlassTierLayoutPlan.shouldPoolTier(poolCount: 15))
        XCTAssertFalse(LoomGlassTierLayoutPlan.shouldPoolTier(poolCount: 16))
    }
}
