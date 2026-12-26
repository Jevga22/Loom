import CLoomHost
import Foundation
import LoomCore

enum KeyboardFocus {
    static func stops(at e: Element) -> Bool {
        !e.style.disabled && (Field.takes(e) || e.kind == .timePicker || e.isInteractive)
    }
}

extension Screen {
    func tabStops(keeping current: Element?) -> [Element] {
        LoomFocusTraversal.order(in: runtime, keeping: current, isInteractive: KeyboardFocus.stops).filter { $0 === current || KeyboardFocus.stops(at: $0) }
    }

    var focusRing: (frame: CGRect, radius: CGFloat)? {
        focused.flatMap { LoomFocusTraversal.ring(around: $0, in: runtime) { self.stableWindow($0).bounds(CGRect(origin: .zero, size: $0.frame.size)) } }
    }

    public func wantFirstField() {
        guard wantedFocus == nil, !holdsKeyboard else { return }
        if runtime.hasPendingChanges || !focusFirstField() { wantedFocus = (nil, false) }
        loom_host_redraw()
    }

    func focusFirstField() -> Bool {
        guard !holdsKeyboard else { return false }
        return meta("typeFocus")?.asString.map { focusField($0, selectAll: false, reveals: false) } == true || focusField(nil, selectAll: false, reveals: false)
    }

    public func cancelDrag() -> Bool { cancelTextDrag() || cancelReorder() || cancelToggle() }

    public func endsOwnStep() -> Bool {
        cancelDrag() || closeSwipes() || operate("escape")
    }

    func operate(_ name: String) -> Bool {
        guard let e = focused, hostHasFocus else { return nestedScreens.contains { $0.operate(name) } }
        guard let action = LoomFocusedControlKey.action(for: name, on: e) else {
            return LoomFocusedControlKey.consumesWhenBusy(name) && isBusy(e)
        }
        hideTooltips()
        loom_host_redraw()
        switch action {
        case .clear:
            unfocus()
        case _ where isBusy(e):
            return true
        case .activate:
            guard LoomFocusedControlKey.canActivate(e) else { return true }
            let center = CGPoint(x: e.frame.width / 2, y: e.frame.height / 2)
            activate(e, center, window(e).apply(center), 0, flipping: e.kind == .toggle ? e : nil)
        case let .adjust(direction):
            guard !e.style.disabled else { return true }
            step(e, by: direction)
        }
        return true
    }
}
