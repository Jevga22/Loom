import Foundation

public enum LoomPointerLockPolicy {
    public enum CapturedPointerAction: Equatable {
        case ignore
        case release
        case accumulate
        case forwardGesture
    }

    public enum GestureCaptureAction: Equatable {
        case none
        case scroll
        case swipe
        case magnify
        case rotate
    }

    public struct Travel: Equatable {
        public private(set) var dx: CGFloat = 0
        public private(set) var dy: CGFloat = 0

        public init() {}

        public var isEmpty: Bool { dx == 0 && dy == 0 }

        public mutating func add(_ dx: CGFloat, _ dy: CGFloat) {
            self.dx += dx
            self.dy += dy
        }

        public mutating func take() -> Travel {
            defer { self = Travel() }
            return self
        }

        public func arguments(locked: Bool, scale: CGFloat = 1) -> [Value] { [.double(Double(dx / scale)), .double(Double(dy / scale)), .bool(locked)] }
    }

    public static let escapeKeyCode: UInt16 = 53

    public static func canBeginLock(
        lookHandlers: Bool,
        alreadyLocked: Bool,
        kind: LoomEventKind,
        hasCaptureHint: Bool,
        hasDisallowedModifier: Bool,
        sameWindow: Bool,
        isKeyWindow: Bool,
        appActive: @autoclosure () -> Bool,
        hasModal: @autoclosure () -> Bool,
        playbackActive: Bool,
        visible: @autoclosure () -> Bool,
        containsPoint: @autoclosure () -> Bool
    ) -> Bool {
        lookHandlers
            && !alreadyLocked
            && kind == .primaryDown
            && hasCaptureHint
            && !hasDisallowedModifier
            && sameWindow
            && isKeyWindow
            && appActive()
            && !hasModal()
            && playbackActive
            && visible()
            && containsPoint()
    }

    public static func shouldReleaseOnMonitor(
        kind: LoomEventKind,
        keyCode: @autoclosure () -> UInt16,
        hasCommand: Bool,
        hasControl: Bool,
        sameWindow: Bool
    ) -> Bool {
        switch kind {
        case .keyDown:
            return keyCode() == escapeKeyCode || hasCommand
        case .secondaryDown:
            return true
        case .primaryDown:
            return hasControl || !sameWindow
        default:
            return false
        }
    }

    public static func capturedPointerAction(kind: LoomEventKind, hasValidTarget: () -> Bool) -> CapturedPointerAction {
        switch kind {
        case .moved, .primaryDragged, .secondaryDragged, .otherDragged:
            return hasValidTarget() ? .accumulate : .release
        case .scroll, .magnify, .rotate, .swipe:
            return .forwardGesture
        default:
            return .ignore
        }
    }

    public static func gestureCaptureAction(
        kind: LoomEventKind,
        containsPoint: Bool,
        hasScrollHandlers: Bool,
        hasScrollHandlerAtPoint: @autoclosure () -> Bool,
        hasSwipeAtPoint: @autoclosure () -> Bool,
        hasPinchHandlers: Bool,
        hasMagnifyAtPoint: @autoclosure () -> Bool,
        hasRotateAtPoint: @autoclosure () -> Bool
    ) -> GestureCaptureAction {
        guard containsPoint else { return .none }
        return routeGesture(
            kind: kind,
            scroll: hasScrollHandlers && hasScrollHandlerAtPoint(),
            swipe: hasSwipeAtPoint(),
            magnify: hasPinchHandlers && hasMagnifyAtPoint(),
            rotate: hasPinchHandlers && hasRotateAtPoint()
        )
    }

    public static func deliverCapturedGesture(
        kind: @autoclosure () -> LoomEventKind,
        lockedPoint: CGPoint?,
        eventPoint: @autoclosure () -> CGPoint,
        hasScrollHandlers: @autoclosure () -> Bool,
        scroll: (CGPoint) -> Bool,
        swipe: (CGPoint) -> Bool,
        magnify: (CGPoint) -> Bool,
        rotate: (CGPoint) -> Bool
    ) {
        let point = lockedPoint ?? eventPoint()
        _ = routeGesture(
            kind: kind(),
            scroll: hasScrollHandlers() && scroll(point),
            swipe: swipe(point),
            magnify: magnify(point),
            rotate: rotate(point)
        )
    }

    private static func routeGesture(
        kind: LoomEventKind,
        scroll: @autoclosure () -> Bool,
        swipe: @autoclosure () -> Bool,
        magnify: @autoclosure () -> Bool,
        rotate: @autoclosure () -> Bool
    ) -> GestureCaptureAction {
        switch kind {
        case .scroll:
            if scroll() { return .scroll }
            return swipe() ? .swipe : .none
        case .magnify:
            return magnify() ? .magnify : .none
        case .rotate:
            return rotate() ? .rotate : .none
        default:
            return .none
        }
    }
}
