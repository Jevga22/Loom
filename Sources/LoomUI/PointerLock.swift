import Foundation
import LoomCore

final class LoomPointerLock {
    weak var element: Element?
    weak var window: LoomHostWindow?
    let point: CGPoint
    var dx: CGFloat = 0
    var dy: CGFloat = 0
    var monitors: [LoomEventMonitor] = []
    var stopFrames: (() -> Void)?
    private let capture: LoomPointerCapture
    private var captured = true

    init(element: Element, point: CGPoint, window: LoomHostWindow, capture: LoomPointerCapture) {
        self.element = element
        self.point = point
        self.window = window
        self.capture = capture
        capture.lock()
    }

    func end() {
        guard captured else { return }
        captured = false
        Self.release(monitors, stopFrames, capture)
        monitors = []
        stopFrames = nil
    }

    private static func release(_ monitors: [LoomEventMonitor], _ stopFrames: (() -> Void)?, _ capture: LoomPointerCapture) {
        monitors.forEach { $0.cancel() }
        stopFrames?()
        capture.unlock()
    }

    deinit {
        guard captured else { return }
        if Thread.isMainThread { return end() }
        DispatchQueue.main.async { [monitors, stopFrames, capture] in Self.release(monitors, stopFrames, capture) }
    }
}

extension LoomView {
    @_spi(LoomTools) public static var pointerCapture = LoomPointerCapture.system
    @_spi(LoomTools) public static var appIsActive: () -> Bool = { LoomView.input.isActive }
    private static weak var pointerLockOwner: LoomView?

    public var pointerLocked: Bool { pointerLockState != nil }

    public static func releaseActivePointerLock() {
        pointerLockOwner?.releasePointerLock()
    }

    public func showInputCaptureHint() {
        guard let text = inputCaptureHint, !text.isEmpty, window != nil, bounds.width > 40, let root = layer else { return }
        let pill = captureHintPill ?? LoomCaptureHintPill()
        captureHintPill = pill
        let ink = theme.color(nil, default: "background"), fill = theme.color(nil, default: "text")
        let caption = LoomCoreTextBackend.Label(text, font: LoomFont.systemFont(ofSize: 12, weight: .medium), color: ink)
        let plan = LoomCaptureHintPlan(text: caption.size, width: bounds.width, top: max(0, visibleRect.minY))
        pill.show(text, ink: ink, frame: plan.frame, label: plan.label, in: root, placedIn: content,
                  scale: window?.backingScaleFactor ?? 2, fill: fill.copy(alpha: 0.86) ?? fill) { context in
            _ = LoomContextInk.drawing(in: context, flipped: false) { caption.draw(at: .zero) }
        }
    }

    public var inputCaptureHintShown: Bool { captureHintPill?.isShown == true }

    public func hideInputCaptureHint() {
        captureHintPill?.hide()
    }

    func lookTarget(at p: CGPoint) -> Element? {
        guard runtime.lookHandlers, let e = hit(runtime.root, p, { $0.style.onLook != nil && !$0.style.disabled })?.0 else { return nil }
        if controlAbove(e, at: p, scrollOnly: false) { return nil }
        return e
    }

    func pointerLockMouseDown(_ event: LoomInputEvent, at p: CGPoint) {
        guard let window,
              LoomPointerLockPolicy.canBeginLock(
                lookHandlers: runtime.lookHandlers,
                alreadyLocked: pointerLockState != nil,
                kind: event.eventKind,
                hasCaptureHint: inputCaptureHint?.isEmpty == false,
                hasDisallowedModifier: !event.eventModifiers.isDisjoint(with: [.control, .command, .option]),
                sameWindow: event.eventWindow === window,
                isKeyWindow: window.isKeyWindow,
                appActive: LoomView.appIsActive(),
                hasModal: LoomView.input.hasModal(over: window),
                playbackActive: playbackActive,
                visible: !isHiddenOrHasHiddenAncestor,
                containsPoint: visibleRect.contains(p)
              ),
              let e = lookTarget(at: p) else { return }
        if window.firstResponder !== self, acceptsFocus { window.makeFirstResponder(self) }
        guard window.firstResponder === self else { return }
        beginPointerLock(e, at: p, in: window)
    }

    private func beginPointerLock(_ e: Element, at p: CGPoint, in window: LoomHostWindow) {
        LoomView.pointerLockOwner?.releasePointerLock()
        let lock = LoomPointerLock(element: e, point: p, window: window, capture: LoomView.pointerCapture)
        pointerLockState = lock
        LoomView.pointerLockOwner = self
        lock.monitors = [LoomView.input.capturePointer(in: window) { [weak self] in self?.releasePointerLock() },
                         LoomView.input.monitor([.keyDown, .primaryDown, .secondaryDown]) { [weak self] event in
                             self?.pointerLockMonitor(event)
                             return false
                         }]
        lock.stopFrames = loomFrames(maxFps: 0) { [weak self] _ in self?.flushPointerLook() }
        deliverLook(e, dx: 0, dy: 0, locked: true)
        showInputCaptureHint()
    }

    public func releasePointerLock() {
        guard let lock = pointerLockState else { return }
        pointerLockState = nil
        if LoomView.pointerLockOwner === self { LoomView.pointerLockOwner = nil }
        lock.end()
        if let e = lock.element, e.style.onLook != nil, attached(e) {
            deliverLook(e, dx: lock.dx, dy: lock.dy, locked: false)
        }
    }

    func pointerLockMonitor(_ event: LoomInputEvent) {
        guard pointerLockState != nil else { return }
        if LoomPointerLockPolicy.shouldReleaseOnMonitor(
            kind: event.eventKind,
            keyCode: event.keyCode,
            hasCommand: event.eventModifiers.contains(.command),
            hasControl: event.eventModifiers.contains(.control),
            sameWindow: event.eventWindow === window
        ) {
            releasePointerLock()
        }
    }

    private func attached(_ e: Element) -> Bool {
        var current: Element? = e
        while let x = current {
            if x === runtime.root { return true }
            current = x.parent
        }
        return false
    }

    func validLookElement() -> Element? {
        guard let lock = pointerLockState, let e = lock.element, e.style.onLook != nil, !e.style.disabled, !e.style.hidden, attached(e),
              let window, window === lock.window, window.isKeyWindow, window.firstResponder === self,
              playbackActive, !isHiddenOrHasHiddenAncestor, visibleRect.contains(lock.point) else { return nil }
        return e
    }

    public func routeCapturedPointer(_ event: LoomInputEvent) -> Bool {
        guard let lock = pointerLockState else { return false }
        switch LoomPointerLockPolicy.capturedPointerAction(kind: event.eventKind, hasValidTarget: { validLookElement() != nil }) {
        case .accumulate:
            lock.dx += event.deltaX
            lock.dy += event.deltaY
            return true
        case .release:
            releasePointerLock()
            return false
        case .forwardGesture:
            deliverCapturedGesture(event)
            return true
        case .ignore:
            return false
        }
    }

    @_spi(LoomTools) public func flushPointerLook() {
        guard let lock = pointerLockState, lock.dx != 0 || lock.dy != 0 else { return }
        guard let e = validLookElement() else {
            releasePointerLock()
            return
        }
        let dx = lock.dx
        let dy = lock.dy
        lock.dx = 0
        lock.dy = 0
        deliverLook(e, dx: dx, dy: dy, locked: true)
    }

    private func deliverLook(_ e: Element, dx: CGFloat, dy: CGFloat, locked: Bool) {
        guard let action = e.style.onLook else { return }
        renderer.tracking = true
        runtime.perform(action: action, on: e, arguments: [.double(Double(dx)), .double(Double(dy)), .bool(locked)])
        updateNow()
        renderer.tracking = false
    }

    public func capturesGesture(_ event: LoomInputEvent) -> Bool {
        if pointerLockState != nil { return true }
        return capturesGesture(event.eventKind, at: convert(event.locationInWindow, from: nil))
    }

    func capturesGesture(_ type: LoomEventKind, at p: CGPoint) -> Bool {
        guard visibleRect.contains(p) else { return false }
        return LoomPointerLockPolicy.gestureCaptureAction(
            kind: type,
            containsPoint: true,
            hasScrollHandlers: runtime.scrollHandlers,
            hasScrollHandlerAtPoint: scrollHandler(at: p) != nil,
            hasSwipeAtPoint: hit(runtime.root, p, { $0.style.onSwipe != nil && !$0.style.disabled }) != nil,
            hasPinchHandlers: runtime.pinchHandlers,
            hasMagnifyAtPoint: hit(runtime.root, p, { $0.style.onMagnify != nil && !$0.style.disabled }) != nil,
            hasRotateAtPoint: hit(runtime.root, p, { $0.style.onRotate != nil && !$0.style.disabled }) != nil
        ) != .none
    }

    public func deliverCapturedGesture(_ event: LoomInputEvent) {
        LoomPointerLockPolicy.deliverCapturedGesture(
            kind: event.eventKind,
            lockedPoint: pointerLockState?.point,
            eventPoint: convert(event.locationInWindow, from: nil),
            hasScrollHandlers: runtime.scrollHandlers,
            scroll: { gestureScroll(event, at: $0) },
            swipe: { swipeScrollWheel(event, at: $0) },
            magnify: { gestureMagnify(event, at: $0) },
            rotate: { gestureRotate(event, at: $0) }
        )
    }
}
