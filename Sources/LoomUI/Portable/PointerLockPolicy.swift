import LoomCore

enum LoomPointerLockPolicy {
    enum CapturedPointerAction: Equatable {
        case ignore
        case release
        case accumulate
        case forwardGesture
    }

    enum GestureCaptureAction: Equatable {
        case none
        case scroll
        case swipe
        case magnify
        case rotate
    }

    static let escapeKeyCode: UInt16 = 53

    static func canBeginLock(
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

    static func shouldReleaseOnMonitor(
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

    static func capturedPointerAction(kind: LoomEventKind, hasValidTarget: () -> Bool) -> CapturedPointerAction {
        switch kind {
        case .moved, .primaryDragged, .secondaryDragged, .otherDragged:
            return hasValidTarget() ? .accumulate : .release
        case .scroll, .magnify, .rotate, .swipe:
            return .forwardGesture
        default:
            return .ignore
        }
    }

    static func gestureCaptureAction(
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
        switch kind {
        case .scroll:
            if hasScrollHandlers && hasScrollHandlerAtPoint() { return .scroll }
            return hasSwipeAtPoint() ? .swipe : .none
        case .magnify:
            return hasPinchHandlers && hasMagnifyAtPoint() ? .magnify : .none
        case .rotate:
            return hasPinchHandlers && hasRotateAtPoint() ? .rotate : .none
        default:
            return .none
        }
    }
}
