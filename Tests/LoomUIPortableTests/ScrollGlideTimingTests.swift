import XCTest
import LoomGeometry
@testable import LoomUI

final class ScrollGlideTimingTests: XCTestCase {
    func testAdvancedFrameTargetUsesDefaultPeriodAndStepsPastNow() {
        XCTAssertEqual(LoomScrollGlideTimingPlan.advancedFrameTarget(target: 1.5, now: 1.2, period: 0.016), 1.5, accuracy: 1e-9)
        let advanced = LoomScrollGlideTimingPlan.advancedFrameTarget(target: 1.0, now: 1.05, period: 0.02)
        XCTAssertEqual(advanced, 1.06, accuracy: 1e-9)
        let fallback = LoomScrollGlideTimingPlan.advancedFrameTarget(target: 0.0, now: 0.01, period: 0)
        XCTAssertEqual(fallback, 1.0 / 60, accuracy: 1e-9)
    }

    func testPacedStepAndBlendStart() {
        XCTAssertTrue(LoomScrollGlideTimingPlan.shouldBlendPacedStep(glideOwned: false, rateDivisor: 2, framePeriod: 1.0 / 60, hasGlideTrack: false, overscrollY: 0))
        XCTAssertFalse(LoomScrollGlideTimingPlan.shouldBlendPacedStep(glideOwned: true, rateDivisor: 2, framePeriod: 1.0 / 60, hasGlideTrack: false, overscrollY: 0))
        XCTAssertFalse(LoomScrollGlideTimingPlan.shouldBlendPacedStep(glideOwned: false, rateDivisor: 1, framePeriod: 1.0 / 60, hasGlideTrack: false, overscrollY: 0))
        XCTAssertFalse(LoomScrollGlideTimingPlan.shouldBlendPacedStep(glideOwned: false, rateDivisor: 2, framePeriod: 1.0 / 60, hasGlideTrack: true, overscrollY: 0))
        XCTAssertFalse(LoomScrollGlideTimingPlan.shouldBlendPacedStep(glideOwned: false, rateDivisor: 2, framePeriod: 1.0 / 60, hasGlideTrack: false, overscrollY: 1))

        XCTAssertFalse(LoomScrollGlideTimingPlan.matchesPacedDelta(moved: 0.5, requested: 0.5))
        XCTAssertTrue(LoomScrollGlideTimingPlan.matchesPacedDelta(moved: 4.0, requested: nil))
        XCTAssertTrue(LoomScrollGlideTimingPlan.matchesPacedDelta(moved: 4.0, requested: 4.2))
        XCTAssertFalse(LoomScrollGlideTimingPlan.matchesPacedDelta(moved: 4.0, requested: 5.0))

        XCTAssertEqual(LoomScrollGlideTimingPlan.pacedBlendStart(target: 2.0, framePeriod: 0.04, rateDivisor: 2, now: 1.95), 1.98, accuracy: 1e-9)
        XCTAssertEqual(LoomScrollGlideTimingPlan.pacedBlendStart(target: 2.0, framePeriod: 0.04, rateDivisor: 2, now: 1.99), 1.99, accuracy: 1e-9)
    }

    func testLookaheadAndRebaseActions() {
        XCTAssertTrue(LoomScrollGlideTimingPlan.shouldRefreshLookahead(now: 1.0, projectionInterval: 1.0, reachFraction: 1.0, projectedUntil: 1.5))
        XCTAssertFalse(LoomScrollGlideTimingPlan.shouldRefreshLookahead(now: 0.9, projectionInterval: 1.0, reachFraction: 1.0, projectedUntil: 1.5))
        XCTAssertEqual(LoomScrollGlideTimingPlan.lookaheadReach(travel: 20, speed: 50, interval: 0.5, remainingDistance: 100, forward: true), 25)
        XCTAssertEqual(LoomScrollGlideTimingPlan.lookaheadReach(travel: 20, speed: 50, interval: 0.5, remainingDistance: 10, forward: false), -10)
        XCTAssertEqual(LoomScrollGlideTimingPlan.lookaheadReach(travel: 0.5, speed: 0.5, interval: 1, remainingDistance: 10, forward: true), 0)

        XCTAssertFalse(LoomScrollGlideTimingPlan.needsRebase(delta: 0, maxY: 100, lastMaxY: 100))
        XCTAssertTrue(LoomScrollGlideTimingPlan.needsRebase(delta: 0.01, maxY: 100, lastMaxY: 100))
        XCTAssertTrue(LoomScrollGlideTimingPlan.needsRebase(delta: 0, maxY: 120, lastMaxY: 100))

        var bounceChecks = 0
        XCTAssertEqual(LoomScrollGlideTimingPlan.rebaseAction(oldBounceTime: nil, newBounceTime: nil, oldRest: 100, newRest: 101, moved: 1, isBouncing: { bounceChecks += 1; return true }(), projectsLazyRows: false), .none)
        XCTAssertEqual(bounceChecks, 0)
        XCTAssertEqual(LoomScrollGlideTimingPlan.rebaseAction(oldBounceTime: 2.0, newBounceTime: 1.5, oldRest: 100, newRest: 100, moved: 0, isBouncing: true, projectsLazyRows: true), .releaseAfterImpact)
        XCTAssertEqual(LoomScrollGlideTimingPlan.rebaseAction(oldBounceTime: 2.0, newBounceTime: 1.5, oldRest: 100, newRest: 100, moved: 0, isBouncing: false, projectsLazyRows: true), .reissueAtEdge)
        XCTAssertEqual(LoomScrollGlideTimingPlan.rebaseAction(oldBounceTime: 1.5, newBounceTime: 2.0, oldRest: 100, newRest: 100, moved: 0, isBouncing: false, projectsLazyRows: true), .invalidateEdge)
        XCTAssertEqual(LoomScrollGlideTimingPlan.rebaseAction(oldBounceTime: nil, newBounceTime: nil, oldRest: 100, newRest: 100.5, moved: 0.5, isBouncing: false, projectsLazyRows: false), .invalidateRebase)
    }
}
