import XCTest
@testable import LoomUI

final class RadialProgressPresentationPolicyTests: XCTestCase {
    private typealias Policy = RadialProgressPresentationPolicy

    func testLayerResetAndRestBoundary() {
        let frame = Policy.layerFrame(diameter: 32)
        XCTAssertEqual(frame, CGRect(x: 0, y: 0, width: 32, height: 32))
        XCTAssertTrue(Policy.needsLayerReset(frame: frame, currentBox: .zero, relayout: false))
        XCTAssertTrue(Policy.needsLayerReset(frame: frame, currentBox: frame, relayout: true))
        XCTAssertFalse(Policy.needsLayerReset(frame: frame, currentBox: frame, relayout: false))
        XCTAssertFalse(Policy.isResting(time: 1, horizon: 2))
        XCTAssertTrue(Policy.isResting(time: 2, horizon: 2))
    }

    func testFirstFrameAnimationAndSettling() {
        XCTAssertEqual(Policy.partDisplayDecision(isSamePart: false, isFirst: true, resting: false, wasDrawn: true),
                       .renderImmediate(cached: true, nextDrawn: false))
        XCTAssertEqual(Policy.partDisplayDecision(isSamePart: false, isFirst: false, resting: false, wasDrawn: false),
                       .renderImmediate(cached: false, nextDrawn: true))
        XCTAssertEqual(Policy.partDisplayDecision(isSamePart: false, isFirst: false, resting: false, wasDrawn: true), .setNeedsDisplay)
        XCTAssertEqual(Policy.partDisplayDecision(isSamePart: false, isFirst: false, resting: true, wasDrawn: true),
                       .renderImmediate(cached: true, nextDrawn: false))
        XCTAssertEqual(Policy.partDisplayDecision(isSamePart: true, isFirst: false, resting: true, wasDrawn: false), .skip)
    }
}
