import Foundation

package struct LoomDragGesture {
    var target: LoomGestureTarget
    var start: CGPoint
    var grab: CGPoint
    var active = false
    var reported = false
    var samples = LoomDragSamples()
}

package extension LoomGestureHost {
    func endDrag() {
        guard gestures.drag != nil else { return }
        gestures.drag = nil
        dragDidEnd()
    }

    func gestureMouseDown(_ p: CGPoint, time: TimeInterval = ProcessInfo.processInfo.systemUptime) {
        endDrag()
        guard let (e, grab) = hit(runtime.root, p, { $0.style.onDrag != nil && !$0.style.disabled }) else { return }
        if e.style.yieldsToControls, controlAbove(e, at: p, scrollOnly: false) { return }
        gestures.drag = LoomDragGesture(target: LoomGestureTarget(e, in: runtime), start: p, grab: grab)
        gestures.drag?.samples.add(p, at: time)
        if runtime.pinchHandlers { updatePinchRouting() }
    }

    func dragArguments(_ e: Element, _ g: inout LoomDragGesture, dx: CGFloat, dy: CGFloat, ended: Bool, time: TimeInterval) -> [Value] {
        let v = g.samples.velocity(at: time)
        let began = !g.reported
        g.reported = true
        let rtl = e.rightToLeft
        return [.double(Double(rtl ? -dx : dx)), .double(Double(dy)), .bool(ended), .double(Double(logicalX(g.grab.x, in: e))), .double(Double(g.grab.y)),
                .double(Double(rtl ? -v.x : v.x)), .double(Double(v.y)), .bool(began), heldModifiers.names]
    }

    func armDragAfterLongPress(_ pressed: Element) {
        guard pressed.style.longPressDelay != nil, var g = gestures.drag, let e = g.target.element, !g.active, pressed === e || isDescendant(pressed, of: e) else { return }
        g.active = true
        gestures.drag = g
    }

    func dragThreshold(for e: Element) -> CGFloat {
        runtime.hasDragThresholds ? e.style.dragThreshold ?? dragThreshold : dragThreshold
    }

    var pressSlop: CGFloat {
        guard runtime.hasDragThresholds, let e = gestures.drag?.target.element else { return dragThreshold }
        return dragThreshold(for: e)
    }

    func isDescendant(_ x: Element, of e: Element) -> Bool {
        var current = x.parent
        while let c = current {
            if c === e { return true }
            current = c.parent
        }
        return false
    }

    func isControl(_ x: Element, scrollOnly: Bool) -> Bool {
        if x.kind.isScroll || x.kind == .list || x.kind == .hlist { return true }
        if scrollOnly { return false }
        return isInteractive(x) || x.style.onPress != nil || x.kind == .textField || x.kind.isFieldInput
    }

    func controlAbove(_ e: Element, at p: CGPoint, scrollOnly: Bool) -> Bool {
        guard let top = hit(runtime.root, p, { $0 === e || self.isDescendant($0, of: e) || self.isControl($0, scrollOnly: scrollOnly) })?.0 else { return false }
        return top !== e && !isDescendant(top, of: e)
    }

    func pointerDeclinesFocus(at p: CGPoint) -> Bool {
        guard runtime.declinesFocus else { return false }
        guard let top = hit(runtime.root, p, { $0.style.declinesFocus || self.isControl($0, scrollOnly: false) })?.0 else { return false }
        return top.style.declinesFocus
    }

    func gestureMouseDragged(_ p: CGPoint, time: TimeInterval = ProcessInfo.processInfo.systemUptime) -> Bool {
        guard var g = gestures.drag, let e = g.target.current(in: runtime), let action = e.style.onDrag else { return false }
        g.samples.add(p, at: time)
        gestures.drag = g
        let dx = p.x - g.start.x, dy = p.y - g.start.y
        if !g.active {
            let threshold = dragThreshold(for: e)
            guard dx != 0 || dy != 0, dx * dx + dy * dy >= threshold * threshold else { return false }
            g.active = true
            gestures.drag = g
        }
        tracksPointer = true
        deferOffscreenRows()
        let arguments = dragArguments(e, &g, dx: dx, dy: dy, ended: false, time: time)
        gestures.drag = g
        runtime.perform(action: action, on: e, arguments: arguments)
        updateIfPending()
        tracksPointer = false
        return true
    }

    func doubleTapMouseUp(_ p: CGPoint, clicks: Int) {
        guard clicks == 2, let (e, local) = hit(runtime.root, p, { $0.style.onDoubleTap != nil && !$0.style.disabled }), let action = e.style.onDoubleTap else { return }
        runtime.perform(action: action, on: e, arguments: [.double(Double(local.x)), .double(Double(local.y))])
    }

    func gestureMouseUp(_ p: CGPoint, time: TimeInterval = ProcessInfo.processInfo.systemUptime) -> Bool {
        defer { endDrag() }
        guard var g = gestures.drag, let e = g.target.current(in: runtime), let action = e.style.onDrag else { return false }
        let dx = p.x - g.start.x, dy = p.y - g.start.y
        guard g.active || (dragThreshold(for: e) == 0 && (dx != 0 || dy != 0)) else { return false }
        if g.samples.last != p { g.samples.add(p, at: time) }
        runtime.perform(action: action, on: e, arguments: dragArguments(e, &g, dx: dx, dy: dy, ended: true, time: time))
        return true
    }

    func gestureMagnify(at p: CGPoint, phase: LoomEventPhase, magnification: CGFloat) -> Bool {
        guard runtime.pinchHandlers else { return false }
        gestures.pinchPoint = p
        let ended = phase == .ended || phase == .cancelled
        if !ended, phase == .began || !gestures.magnifyResolved {
            gestures.magnifyResolved = true
            if let active = activePointerTarget({ $0.style.onMagnify != nil }) {
                gestures.magnifyTarget = active
            } else {
                gestures.magnifyTarget = hit(runtime.root, p, { $0.style.onMagnify != nil && !$0.style.disabled })?.0
                if let t = gestures.magnifyTarget, t.style.yieldsToControls, controlAbove(t, at: p, scrollOnly: false) { gestures.magnifyTarget = nil }
            }
        }
        let target = gestures.magnifyTarget
        if ended {
            gestures.magnifyTarget = nil
            gestures.magnifyResolved = false
        }
        guard let e = target, let action = e.style.onMagnify else { return false }
        tracksPointer = true
        let local = localPoint(p, in: e)
        runtime.perform(action: action, on: e, arguments: [.double(Double(magnification)), .bool(ended), .double(Double(local.x)), .double(Double(local.y)), .bool(phase == .cancelled)])
        updateNow()
        tracksPointer = false
        return true
    }

    func gestureRotate(at p: CGPoint, phase: LoomEventPhase, degrees: CGFloat) -> Bool {
        guard runtime.pinchHandlers else { return false }
        gestures.pinchPoint = p
        let ended = phase == .ended || phase == .cancelled
        if !ended, phase == .began || !gestures.rotateResolved {
            gestures.rotateResolved = true
            if let active = activePointerTarget({ $0.style.onRotate != nil }) {
                gestures.rotateTarget = active
            } else {
                gestures.rotateTarget = hit(runtime.root, p, { $0.style.onRotate != nil && !$0.style.disabled })?.0
                if let t = gestures.rotateTarget, t.style.yieldsToControls, controlAbove(t, at: p, scrollOnly: false) { gestures.rotateTarget = nil }
            }
        }
        let target = gestures.rotateTarget
        if ended {
            gestures.rotateTarget = nil
            gestures.rotateResolved = false
        }
        guard let e = target, let action = e.style.onRotate else { return false }
        tracksPointer = true
        let local = localPoint(p, in: e)
        runtime.perform(action: action, on: e, arguments: [.double(Double(degrees)), .bool(ended), .double(Double(local.x)), .double(Double(local.y)), .bool(phase == .cancelled)])
        updateNow()
        tracksPointer = false
        return true
    }

    func pressBegin(at p: CGPoint) {
        guard runtime.pressHandlers else { return }
        pressEnd(at: nil)
        guard let (e, local) = hit(runtime.root, p, { $0.style.onPress != nil && !$0.style.disabled }), let action = e.style.onPress else { return }
        if e.style.yieldsToControls, controlAbove(e, at: p, scrollOnly: false) { return }
        gestures.press = LoomGestureTarget(e, in: runtime)
        gestures.pressedPoint = p
        if runtime.pinchHandlers { updatePinchRouting() }
        runtime.perform(action: action, on: e, arguments: [.bool(true), .double(Double(local.x)), .double(Double(local.y))])
    }

    func pressEnd(at p: CGPoint?) {
        guard let e = currentPressElement() else { return }
        gestures.press = nil
        guard let action = e.style.onPress else { return }
        let point = p ?? gestures.pressedPoint
        let origin = rect(of: e).origin
        runtime.perform(action: action, on: e, arguments: [.bool(false), .double(Double(point.x - origin.x)), .double(Double(point.y - origin.y))])
    }

    func localPoint(_ p: CGPoint, in e: Element) -> CGPoint {
        let origin = rect(of: e).origin
        return CGPoint(x: logicalX(p.x - origin.x, in: e), y: p.y - origin.y)
    }

    func logicalX(_ x: CGFloat, in e: Element) -> CGFloat {
        e.rightToLeft ? e.frame.width - x : x
    }

    func gestureScroll(at p: CGPoint, phase: LoomEventPhase, momentum: LoomEventPhase, dx: CGFloat, dy: CGFloat, timestamp: TimeInterval, precise: Bool = true, modifiers: LoomModifierFlags = [], inverted: Bool = false) -> Bool {
        guard runtime.scrollHandlers else { return false }
        gestures.scrollPoint = p
        if !momentum.isEmpty {
            guard gestures.scrollMomentumClaimed else { return false }
            let target = gestures.scrollMomentumTarget
            if momentum == .ended || momentum == .cancelled {
                gestures.scrollMomentumClaimed = false
                gestures.scrollMomentumTarget = nil
            }
            guard let e = target else { return true }
            let momentumPhase = momentum == .began ? "began" : (momentum == .ended ? "ended" : (momentum == .cancelled ? "cancelled" : "changed"))
            return deliverScroll(e, at: p, dx: dx, dy: dy, phase: "", momentum: true, timestamp: timestamp, precise: precise, modifiers: modifiers, inverted: inverted, momentumPhase: momentumPhase)
        }
        if phase.isEmpty {
            guard let e = scrollHandler(at: p) else { return false }
            return deliverScroll(e, at: p, dx: dx, dy: dy, phase: "", momentum: false, timestamp: timestamp, precise: precise, modifiers: modifiers, inverted: inverted)
        }
        if phase == .mayBegin { return false }
        let ended = phase == .ended || phase == .cancelled
        if !ended, phase == .began || !gestures.scrollResolved {
            gestures.scrollResolved = true
            gestures.scrollMomentumTarget = nil
            gestures.scrollMomentumClaimed = false
            gestures.scrollTarget = scrollHandler(at: p)
        }
        let target = gestures.scrollTarget
        if ended {
            gestures.scrollTarget = nil
            gestures.scrollResolved = false
            gestures.scrollMomentumClaimed = phase == .ended && target != nil
            gestures.scrollMomentumTarget = gestures.scrollMomentumClaimed ? target : nil
        }
        guard let e = target else { return false }
        let name = phase == .began ? "began" : (phase == .ended ? "ended" : (phase == .cancelled ? "cancelled" : "changed"))
        return deliverScroll(e, at: p, dx: dx, dy: dy, phase: name, momentum: false, timestamp: timestamp, precise: precise, modifiers: modifiers, inverted: inverted)
    }

    func scrollHandler(at p: CGPoint) -> Element? {
        guard let e = hit(runtime.root, p, { $0.style.onScroll != nil && !$0.style.disabled })?.0 else { return nil }
        if e.style.yieldsToControls, controlAbove(e, at: p, scrollOnly: true) { return nil }
        return e
    }

    func cancelScrollGestures() {
        _ = gestureMagnify(at: gestures.pinchPoint, phase: .cancelled, magnification: 0)
        _ = gestureRotate(at: gestures.pinchPoint, phase: .cancelled, degrees: 0)
        let target = gestures.scrollTarget
        gestures.scrollTarget = nil
        gestures.scrollResolved = false
        gestures.scrollMomentumTarget = nil
        gestures.scrollMomentumClaimed = false
        gestures.magnifyTarget = nil
        gestures.rotateTarget = nil
        gestures.magnifyResolved = false
        gestures.rotateResolved = false
        guard let e = target else { return }
        _ = deliverScroll(e, at: gestures.scrollPoint, dx: 0, dy: 0, phase: "cancelled", momentum: false, timestamp: ProcessInfo.processInfo.systemUptime, precise: true, modifiers: [])
    }

    private func deliverScroll(_ e: Element, at p: CGPoint, dx: CGFloat, dy: CGFloat, phase: String, momentum: Bool, timestamp: TimeInterval, precise: Bool, modifiers: LoomModifierFlags, inverted: Bool = false, momentumPhase: String = "") -> Bool {
        guard let action = e.style.onScroll else { return false }
        let local = localPoint(p, in: e)
        tracksPointer = true
        runtime.perform(action: action, on: e, arguments: [.double(Double(e.rightToLeft ? -dx : dx)), .double(Double(dy)), .string(phase), .bool(momentum), .double(Double(local.x)), .double(Double(local.y)), .double(timestamp), .bool(precise), modifiers.names, .bool(inverted), .string(momentumPhase)])
        updateNow()
        tracksPointer = false
        return true
    }
}
