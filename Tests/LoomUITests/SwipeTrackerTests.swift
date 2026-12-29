import AppKit
import XCTest
import LoomNavigation

final class LoomSwipeTrackerTests: XCTestCase {
    func testOnlyAnActiveHorizontalAncestorConsumesTheSwipe() {
        final class Item: LoomHorizontalScrollConsumer {
            var parent: Item?
            var enabled = false
            func consumesHorizontalScroll(atWindowPoint point: NSPoint) -> Bool { enabled && point.x > 0 }
        }
        let child = Item(), parent = Item()
        child.parent = parent
        parent.enabled = true
        XCTAssertTrue(LoomSwipeTracker.isConsumed(at: CGPoint(x: 1, y: 0), startingAt: child, parent: \.parent))
        XCTAssertFalse(LoomSwipeTracker.isConsumed(at: .zero, startingAt: child, parent: \.parent))
        XCTAssertFalse(LoomSwipeTracker.isConsumed(at: .zero, startingAt: parent.parent, parent: \.parent))
    }

    func testFingerDeltaFollowsScrollDirectionAndLayoutDirection() {
        XCTAssertEqual(LoomSwipeTracker.fingerDelta(scrollingDeltaX: 5, inverted: true, rightToLeft: false), 5)
        XCTAssertEqual(LoomSwipeTracker.fingerDelta(scrollingDeltaX: 5, inverted: false, rightToLeft: false), -5)
        XCTAssertEqual(LoomSwipeTracker.fingerDelta(scrollingDeltaX: 5, inverted: true, rightToLeft: true), -5)
        XCTAssertTrue(LoomSwipeTracker.begins(scrollingDeltaX: 3, scrollingDeltaY: 0))
        XCTAssertFalse(LoomSwipeTracker.begins(scrollingDeltaX: 3, scrollingDeltaY: 1))
        XCTAssertFalse(LoomSwipeTracker.begins(scrollingDeltaX: 0, scrollingDeltaY: 0))
    }

    func testTheFirstMoveStartsAtZeroAndLaterMovesAccumulateTowardTheDirection() {
        var back = LoomSwipeTracker(fingerDelta: 4, at: 0)
        XCTAssertEqual(back.direction, .back)
        back.track(fingerDelta: 4, at: 0.01)
        XCTAssertTrue(back.moved)
        XCTAssertEqual(back.distance, 0)
        back.track(fingerDelta: 30, at: 0.02)
        back.track(fingerDelta: -10, at: 0.03)
        XCTAssertEqual(back.distance, 20)

        var forward = LoomSwipeTracker(fingerDelta: -4, at: 0)
        XCTAssertEqual(forward.direction, .forward)
        forward.track(fingerDelta: -4, at: 0.01)
        forward.track(fingerDelta: -30, at: 0.02)
        XCTAssertEqual(forward.distance, 30)
        forward.settle(at: 12)
        XCTAssertEqual(forward.distance, 12)
    }

    func testFinishingPreservesTravelAndAbortingNeverCommits() {
        var swipe = LoomSwipeTracker(fingerDelta: 2, at: 0)
        XCTAssertEqual(swipe.phase, .began)
        swipe.track(fingerDelta: 2, at: 0.01)
        swipe.track(fingerDelta: 140, at: 0.02)
        XCTAssertEqual(swipe.phase, .changed)
        let finished = swipe.ending(width: 400, at: 0.03, cancelled: false, flings: true)
        XCTAssertEqual(finished.phase, .committed)
        XCTAssertEqual(finished.distance, 140)
        var cancelled = swipe.aborted
        cancelled.track(fingerDelta: 60, at: 0.04)
        cancelled.settle(at: 10)
        XCTAssertEqual(cancelled.distance, 140)
        XCTAssertEqual(cancelled.ending(width: 400, at: 0.05, cancelled: false, flings: true).phase, .cancelled)
        XCTAssertEqual(swipe.ending(width: 400, at: 0.03, cancelled: true, flings: true).phase, .cancelled)
    }

    func testPreloadedStackShowsOnlyTheFinalPageWithoutMotion() {
        let root = NSObject(), first = NSObject(), second = NSObject(), last = NSObject()
        let navigation = LoomNavigationController(root: root)
        navigation.push(second)
        navigation.push(contentsOf: []) { _ in XCTFail("An empty batch cannot change the display") }
        var displayed: [NSObject] = []
        let disabled = CATransaction.disableActions()
        navigation.push(contentsOf: [first, second, first, last]) { page in
            XCTAssertTrue(CATransaction.disableActions())
            XCTAssertEqual(navigation.screens, [root, second, first, last])
            displayed.append(page)
        }
        XCTAssertEqual(CATransaction.disableActions(), disabled)
        XCTAssertEqual(displayed, [last])
        XCTAssertTrue(navigation.pop() === last)
        XCTAssertTrue(navigation.pop() === first)
        XCTAssertTrue(navigation.pop() === second)
        XCTAssertNil(navigation.pop())
    }

    func testStackAndInteractiveTransitionCommitFromTheTrackedDistance() {
        let root = NSObject(), child = NSObject()
        let navigation = LoomNavigationController(root: root)
        navigation.push(child)
        var swipe = LoomSwipeTracker(fingerDelta: 5, at: 0)
        swipe.track(fingerDelta: 5, at: 0.01)
        swipe.track(fingerDelta: 160, at: 0.02)
        let frame = LoomNavigationStage.swipePosition(delta: swipe.distance, width: 480, activeX: 0, previousX: -160, fullSlide: false)
        swipe.settle(at: frame.position)
        let plan = LoomTransitionPlan(isPush: false, geometry: LoomStageGeometry(width: 480), incoming: .init(), outgoing: .init(),
                                      outgoingX: frame.position, interactiveX: frame.previous)
        XCTAssertEqual(plan.incomingFrom, frame.previous)
        XCTAssertEqual(plan.outgoingTo, 480)
        XCTAssertTrue(navigation.pop() === child)
        XCTAssertNil(navigation.pop())
        XCTAssertTrue(navigation.screens.first === root)
    }
}
