import Foundation
import struct LoomNavigation.LoomSwipeTracker
import protocol LoomNavigation.LoomHorizontalScrollConsumer
import XCTest

final class LoomPortableSwipePolicyTests: XCTestCase {
    func testHorizontalGestureDirectionUsesLayoutAndScrollInversion() {
        let cases: [(Bool, Bool, CGFloat)] = [
            (true, false, 5), (false, false, -5), (true, true, -5), (false, true, 5)
        ]
        for (inverted, rightToLeft, expected) in cases {
            let input = LoomSwipeTracker.fingerDelta(scrollingDeltaX: 5, inverted: inverted, rightToLeft: rightToLeft)
            XCTAssertEqual(input, expected)
            let swipe = LoomNavigation.LoomSwipeTracker(fingerDelta: input, at: 0)
            XCTAssertEqual(swipe.direction, expected > 0 ? .back : .forward)
        }
        XCTAssertFalse(LoomSwipeTracker.begins(scrollingDeltaX: 5, scrollingDeltaY: 1))
        XCTAssertFalse(LoomSwipeTracker.begins(scrollingDeltaX: 0, scrollingDeltaY: 0))
        XCTAssertTrue(LoomSwipeTracker.begins(scrollingDeltaX: -5, scrollingDeltaY: 0))
    }

    func testHorizontalOwnershipReachesTheFirstActiveAncestor() {
        final class Node: LoomNavigation.LoomHorizontalScrollConsumer {
            var parent: Node?
            var active = false

            func consumesHorizontalScroll(atWindowPoint point: CGPoint) -> Bool {
                active && point.x > 0
            }
        }

        let hit = Node(), parent = Node()
        hit.parent = parent
        let point = CGPoint(x: 5, y: 1)
        XCTAssertFalse(LoomSwipeTracker.isConsumed(at: point, startingAt: hit, parent: \.parent))
        parent.active = true
        XCTAssertTrue(LoomSwipeTracker.isConsumed(at: point, startingAt: hit, parent: \.parent))
        XCTAssertFalse(LoomSwipeTracker.isConsumed(at: .zero, startingAt: hit, parent: \.parent))
    }

    func testCancellationAndCompletedStatesPreserveMeasuredDistance() {
        var swipe = LoomSwipeTracker(fingerDelta: 6, at: 0)
        swipe.track(fingerDelta: 6, at: 0.02)
        XCTAssertTrue(swipe.moved)
        XCTAssertEqual(swipe.distance, 0)
        swipe.track(fingerDelta: 140, at: 0.04)
        let committed = swipe.ending(width: 400, at: 0.05, cancelled: false, flings: true)
        XCTAssertEqual(committed.phase, .committed)
        var cancelled = swipe.ending(width: 400, at: 0.05, cancelled: true, flings: true)
        XCTAssertEqual(cancelled.phase, .cancelled)
        XCTAssertEqual(cancelled, swipe.aborted)
        cancelled.track(fingerDelta: 40, at: 0.06)
        cancelled.settle(at: 0)
        XCTAssertEqual(cancelled.distance, 140)
        XCTAssertEqual(committed.distance, cancelled.distance)
    }
}
