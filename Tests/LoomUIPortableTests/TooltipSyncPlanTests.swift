import XCTest
@testable import LoomUI

final class TooltipSyncPlanTests: XCTestCase {
    func testDebounceAndVisibilityRules() {
        XCTAssertEqual(LoomTooltipSyncPlan.debounceInterval, 0.15, accuracy: 0.0001)
        XCTAssertTrue(LoomTooltipSyncPlan.shouldReschedule(wait: 0.01))
        XCTAssertFalse(LoomTooltipSyncPlan.shouldReschedule(wait: 0.005))
        XCTAssertTrue(LoomTooltipSyncPlan.shouldSync(includingProjection: true, hasRenderLayerHost: true, syncScheduled: true))
        XCTAssertTrue(LoomTooltipSyncPlan.shouldSync(includingProjection: false, hasRenderLayerHost: false, syncScheduled: false))
        XCTAssertFalse(LoomTooltipSyncPlan.shouldSync(includingProjection: false, hasRenderLayerHost: true, syncScheduled: false))
        XCTAssertFalse(LoomTooltipSyncPlan.shouldSync(includingProjection: false, hasRenderLayerHost: false, syncScheduled: true))
        XCTAssertTrue(LoomTooltipSyncPlan.shouldClearTags(realizedTooltipCount: 0, hasExistingTags: true))
        XCTAssertFalse(LoomTooltipSyncPlan.shouldClearTags(realizedTooltipCount: 0, hasExistingTags: false))
        XCTAssertTrue(LoomTooltipSyncPlan.isVisibleOnScreen(isNull: false, width: 10, height: 10))
        XCTAssertFalse(LoomTooltipSyncPlan.isVisibleOnScreen(isNull: true, width: 10, height: 10))
        XCTAssertFalse(LoomTooltipSyncPlan.isVisibleOnScreen(isNull: false, width: 0, height: 10))
        XCTAssertFalse(LoomTooltipSyncPlan.hasChanges(prefix: 3, foundCount: 3, existingCount: 3))
        XCTAssertTrue(LoomTooltipSyncPlan.hasChanges(prefix: 2, foundCount: 3, existingCount: 3))
    }
}
