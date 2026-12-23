import LoomCore
@testable import LoomUI
import XCTest

final class GlassPlacementMotionPolicyTests: XCTestCase {
    func testInstalledGroupUsesLocalTimeAndRetainsIdentity() throws {
        let group = try XCTUnwrap(LoomGlassPlacementInterval(
            now: 10, localNow: 15, installed: 8, justInstalled: false, beginTime: 0, offset: 1,
            child: (3, 1), duration: 4, spring: nil, localTime: { $0 + 5 }
        ))
        XCTAssertEqual(group.start, 9)
        XCTAssertTrue(group.matches(installed: 8, beginTime: 4))
        XCTAssertFalse(group.matches(installed: 9, beginTime: 0))
        XCTAssertEqual(group.remaining(at: 10)?.progress, 0.25)
        XCTAssertEqual(group.remaining(at: 10)?.duration, 3)
        XCTAssertNil(group.remaining(at: 13))
        XCTAssertTrue(group.endsAfter(nil))
        XCTAssertFalse(group.endsAfter(group))

        let delayed = try XCTUnwrap(LoomGlassPlacementInterval(
            now: 10, localNow: 15, installed: nil, justInstalled: false, beginTime: 17, offset: 0,
            child: nil, duration: 0, spring: (1, 1), localTime: { $0 }
        ))
        XCTAssertTrue(delayed.matches(installed: 5, beginTime: 17))
        XCTAssertFalse(delayed.matches(installed: nil, beginTime: 0))
        XCTAssertEqual(delayed.duration, 2 * .pi)
        XCTAssertEqual(delayed.remaining(at: 10)?.progress, 0)
        XCTAssertTrue(delayed.endsAfter(group))
    }

    func testSamplingCombinesOnlyAnimatedComponents() {
        var frame = LoomGlassPlacementFrame(position: CGPoint(x: 2, y: 3), bounds: .zero, anchor: .zero)
        let bounds = CGRect(x: 5, y: 6, width: 7, height: 8)
        frame.sample(path: "position.y", point: nil, rect: nil, size: nil, scalar: 9,
                     presentedPosition: .zero, presentedBounds: nil)
        frame.sample(path: "bounds.size", point: nil, rect: nil, size: nil, scalar: nil,
                     presentedPosition: nil, presentedBounds: bounds)
        frame.sample(path: "bounds.origin.x", point: nil, rect: nil, size: nil, scalar: 4,
                     presentedPosition: nil, presentedBounds: bounds)
        XCTAssertEqual(frame.position, CGPoint(x: 2, y: 9))
        XCTAssertEqual(frame.bounds, CGRect(x: 4, y: 0, width: 7, height: 8))
    }

    func testFollowingPressUsesRelativePosition() {
        let start = CGPoint(x: 2, y: 3)
        let point = CGPoint(x: 6, y: 5)
        let delta = LoomGlassTouchPlan.delta(from: start, to: point, tracking: true)
        XCTAssertEqual(LoomGlassPressGeometry.translation(position: point, center: start, offset: delta, scaleX: 2, scaleY: 0.5),
                       CGPoint(x: 8, y: 1))
        XCTAssertEqual(LoomGlassTouchPlan.delta(from: start, to: point, tracking: false), .zero)
    }
}
