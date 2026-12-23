import XCTest
import LoomCore
@testable import LoomUI

final class PointerLockPolicyTests: XCTestCase {
    func testCanBeginLockRequiresAllConditions() {
        XCTAssertTrue(LoomPointerLockPolicy.canBeginLock(
            lookHandlers: true,
            alreadyLocked: false,
            kind: .primaryDown,
            hasCaptureHint: true,
            hasDisallowedModifier: false,
            sameWindow: true,
            isKeyWindow: true,
            appActive: true,
            hasModal: false,
            playbackActive: true,
            visible: true,
            containsPoint: true
        ))
        XCTAssertFalse(LoomPointerLockPolicy.canBeginLock(
            lookHandlers: true,
            alreadyLocked: true,
            kind: .primaryDown,
            hasCaptureHint: true,
            hasDisallowedModifier: false,
            sameWindow: true,
            isKeyWindow: true,
            appActive: true,
            hasModal: false,
            playbackActive: true,
            visible: true,
            containsPoint: true
        ))
        XCTAssertFalse(LoomPointerLockPolicy.canBeginLock(
            lookHandlers: true,
            alreadyLocked: false,
            kind: .primaryDown,
            hasCaptureHint: true,
            hasDisallowedModifier: false,
            sameWindow: true,
            isKeyWindow: true,
            appActive: true,
            hasModal: true,
            playbackActive: true,
            visible: true,
            containsPoint: true
        ))
        XCTAssertFalse(LoomPointerLockPolicy.canBeginLock(
            lookHandlers: true,
            alreadyLocked: false,
            kind: .secondaryDown,
            hasCaptureHint: true,
            hasDisallowedModifier: false,
            sameWindow: true,
            isKeyWindow: true,
            appActive: true,
            hasModal: false,
            playbackActive: true,
            visible: true,
            containsPoint: true
        ))
    }

    func testShouldReleaseOnMonitor() {
        XCTAssertTrue(LoomPointerLockPolicy.shouldReleaseOnMonitor(kind: .keyDown, keyCode: 53, hasCommand: false, hasControl: false, sameWindow: true))
        XCTAssertTrue(LoomPointerLockPolicy.shouldReleaseOnMonitor(kind: .keyDown, keyCode: 0, hasCommand: true, hasControl: false, sameWindow: true))
        XCTAssertFalse(LoomPointerLockPolicy.shouldReleaseOnMonitor(kind: .keyDown, keyCode: 0, hasCommand: false, hasControl: false, sameWindow: true))
        XCTAssertTrue(LoomPointerLockPolicy.shouldReleaseOnMonitor(kind: .secondaryDown, keyCode: 0, hasCommand: false, hasControl: false, sameWindow: true))
        XCTAssertTrue(LoomPointerLockPolicy.shouldReleaseOnMonitor(kind: .primaryDown, keyCode: 0, hasCommand: false, hasControl: true, sameWindow: true))
        XCTAssertTrue(LoomPointerLockPolicy.shouldReleaseOnMonitor(kind: .primaryDown, keyCode: 0, hasCommand: false, hasControl: false, sameWindow: false))
        XCTAssertFalse(LoomPointerLockPolicy.shouldReleaseOnMonitor(kind: .primaryDown, keyCode: 0, hasCommand: false, hasControl: false, sameWindow: true))
        XCTAssertFalse(LoomPointerLockPolicy.shouldReleaseOnMonitor(kind: .moved, keyCode: 0, hasCommand: true, hasControl: true, sameWindow: false))
    }

    func testCapturedPointerAction() {
        XCTAssertEqual(LoomPointerLockPolicy.capturedPointerAction(kind: .moved, hasValidTarget: { true }), .accumulate)
        XCTAssertEqual(LoomPointerLockPolicy.capturedPointerAction(kind: .primaryDragged, hasValidTarget: { false }), .release)
        XCTAssertEqual(LoomPointerLockPolicy.capturedPointerAction(kind: .scroll, hasValidTarget: { false }), .forwardGesture)
        XCTAssertEqual(LoomPointerLockPolicy.capturedPointerAction(kind: .magnify, hasValidTarget: { false }), .forwardGesture)
        XCTAssertEqual(LoomPointerLockPolicy.capturedPointerAction(kind: .keyDown, hasValidTarget: { true }), .ignore)
    }

    func testGestureCaptureAction() {
        XCTAssertEqual(LoomPointerLockPolicy.gestureCaptureAction(kind: .scroll, containsPoint: false, hasScrollHandlers: true, hasScrollHandlerAtPoint: true, hasSwipeAtPoint: true, hasPinchHandlers: true, hasMagnifyAtPoint: true, hasRotateAtPoint: true), .none)
        XCTAssertEqual(LoomPointerLockPolicy.gestureCaptureAction(kind: .scroll, containsPoint: true, hasScrollHandlers: true, hasScrollHandlerAtPoint: true, hasSwipeAtPoint: true, hasPinchHandlers: false, hasMagnifyAtPoint: false, hasRotateAtPoint: false), .scroll)
        XCTAssertEqual(LoomPointerLockPolicy.gestureCaptureAction(kind: .scroll, containsPoint: true, hasScrollHandlers: true, hasScrollHandlerAtPoint: false, hasSwipeAtPoint: true, hasPinchHandlers: false, hasMagnifyAtPoint: false, hasRotateAtPoint: false), .swipe)
        XCTAssertEqual(LoomPointerLockPolicy.gestureCaptureAction(kind: .magnify, containsPoint: true, hasScrollHandlers: false, hasScrollHandlerAtPoint: false, hasSwipeAtPoint: false, hasPinchHandlers: true, hasMagnifyAtPoint: true, hasRotateAtPoint: false), .magnify)
        XCTAssertEqual(LoomPointerLockPolicy.gestureCaptureAction(kind: .rotate, containsPoint: true, hasScrollHandlers: false, hasScrollHandlerAtPoint: false, hasSwipeAtPoint: false, hasPinchHandlers: false, hasMagnifyAtPoint: false, hasRotateAtPoint: true), .none)
    }

    func testCapturedScrollDeliversAtOnePointAndFallsBackToSwipe() {
        let eventPoint = CGPoint(x: 20, y: 30)
        let cases: [(hasScrollHandlers: Bool, consumesScroll: Bool, expected: [String])] = [
            (true, true, ["scroll handlers", "scroll"]),
            (true, false, ["scroll handlers", "scroll", "swipe"]),
            (false, true, ["scroll handlers", "swipe"]),
        ]

        for lockedPoint in [CGPoint.zero, nil] {
            for scenario in cases {
                var calls: [String] = []
                func record(_ call: String, at point: CGPoint, returning result: Bool) -> Bool {
                    XCTAssertEqual(point, lockedPoint ?? eventPoint)
                    calls.append(call)
                    return result
                }
                func convertPoint() -> CGPoint {
                    calls.append("convert")
                    return eventPoint
                }
                func eventKind() -> LoomEventKind {
                    calls.append("event kind")
                    return .scroll
                }
                func hasScrollHandlers() -> Bool {
                    calls.append("scroll handlers")
                    return scenario.hasScrollHandlers
                }

                LoomPointerLockPolicy.deliverCapturedGesture(
                    kind: eventKind(),
                    lockedPoint: lockedPoint,
                    eventPoint: convertPoint(),
                    hasScrollHandlers: hasScrollHandlers(),
                    scroll: { record("scroll", at: $0, returning: scenario.consumesScroll) },
                    swipe: { record("swipe", at: $0, returning: false) },
                    magnify: { record("magnify", at: $0, returning: false) },
                    rotate: { record("rotate", at: $0, returning: false) }
                )

                let expected = (lockedPoint == nil ? ["convert"] : []) + ["event kind"] + scenario.expected
                XCTAssertEqual(calls, expected)
            }
        }
    }

    func testCapturedPinchesDeliverIndependentlyAndOtherEventsAreIgnored() {
        let lockedPoint = CGPoint(x: 40, y: 50)
        let cases: [(kind: LoomEventKind, expected: [LoomEventKind])] = [
            (.magnify, [.magnify]),
            (.rotate, [.rotate]),
            (.swipe, []),
            (.smartMagnify, []),
            (.moved, []),
        ]

        for scenario in cases {
            var deliveries: [LoomEventKind] = []
            func record(_ kind: LoomEventKind, at point: CGPoint) -> Bool {
                XCTAssertEqual(point, lockedPoint)
                deliveries.append(kind)
                return false
            }
            func unexpectedConversion() -> CGPoint {
                XCTFail("The lock point should skip coordinate conversion")
                return .zero
            }
            func unexpectedScrollProbe() -> Bool {
                XCTFail("Only scroll delivery checks for scroll handlers")
                return true
            }

            LoomPointerLockPolicy.deliverCapturedGesture(
                kind: scenario.kind,
                lockedPoint: lockedPoint,
                eventPoint: unexpectedConversion(),
                hasScrollHandlers: unexpectedScrollProbe(),
                scroll: { record(.scroll, at: $0) },
                swipe: { record(.swipe, at: $0) },
                magnify: { record(.magnify, at: $0) },
                rotate: { record(.rotate, at: $0) }
            )

            XCTAssertEqual(deliveries, scenario.expected)
        }
    }

    func testShortCircuitSkipsExpensiveProbes() {
        var probes = 0
        func probe(_ value: Bool) -> Bool {
            probes += 1
            return value
        }
        XCTAssertFalse(LoomPointerLockPolicy.canBeginLock(
            lookHandlers: false,
            alreadyLocked: false,
            kind: .primaryDown,
            hasCaptureHint: true,
            hasDisallowedModifier: false,
            sameWindow: true,
            isKeyWindow: true,
            appActive: probe(true),
            hasModal: probe(false),
            playbackActive: true,
            visible: probe(true),
            containsPoint: probe(true)
        ))
        XCTAssertEqual(probes, 0)

        XCTAssertEqual(LoomPointerLockPolicy.gestureCaptureAction(
            kind: .magnify,
            containsPoint: true,
            hasScrollHandlers: true,
            hasScrollHandlerAtPoint: probe(true),
            hasSwipeAtPoint: probe(true),
            hasPinchHandlers: true,
            hasMagnifyAtPoint: true,
            hasRotateAtPoint: probe(true)
        ), .magnify)
        XCTAssertEqual(probes, 0)

        XCTAssertEqual(LoomPointerLockPolicy.gestureCaptureAction(
            kind: .scroll,
            containsPoint: true,
            hasScrollHandlers: true,
            hasScrollHandlerAtPoint: true,
            hasSwipeAtPoint: probe(true),
            hasPinchHandlers: true,
            hasMagnifyAtPoint: probe(true),
            hasRotateAtPoint: probe(true)
        ), .scroll)
        XCTAssertEqual(probes, 0)
    }

    func testTravelAddsUpUntilItIsTaken() {
        var travel = LoomPointerLockPolicy.Travel()
        XCTAssertTrue(travel.isEmpty)
        travel.add(3, -1)
        travel.add(1, 5)
        XCTAssertEqual(travel.arguments(locked: true, scale: 2), [.double(2), .double(2), .bool(true)])
        XCTAssertEqual(travel.take().arguments(locked: false), [.double(4), .double(4), .bool(false)])
        XCTAssertTrue(travel.isEmpty)
        travel.add(2, 0)
        travel.add(-2, 0)
        XCTAssertTrue(travel.isEmpty)
    }
}
