import Foundation
import LoomCore

extension LoomView {
    var isPassivePreview: Bool {
        var parent = superview
        while let view = parent {
            if (view as? LoomNativeContainerView)?.surface?.passive == true { return true }
            parent = view.superview
        }
        return false
    }

    func focusables(keeping kept: Element? = nil) -> [Element] {
        LoomFocusTraversal.order(in: runtime, keeping: kept, isInteractive: isInteractive)
    }

    func clearFocusOutsideSelection() {
        if let focused, !LoomFocusTraversal.isVisible(focused, in: runtime, forTab: false) { focus(nil) }
    }

    public func absoluteFrame(_ e: Element) -> CGRect {
        LoomFocusTraversal.absoluteFrame(e)
    }

    public func moveFocus(forward: Bool) {
        let items = focusables(keeping: focused)
        if let next = LoomFocusTraversal.next(in: items, after: focused, forward: forward) { focus(next) }
    }

    public func focus(_ e: Element?) {
        if e != nil, isPassivePreview { return }
        if let e, e.style.disabled, e.kind == .textField || e.kind.isFieldInput { return }
        focused = e
        defer { publishFocusedField() }
        guard let e = e else {
            focusRing.isHidden = true
            return
        }
        guard takeFirstResponder(for: e) else {
            focusRing.isHidden = true
            focusRing.removeFromSuperlayer()
            return
        }
        revealFocused()
    }

    func holdsFirstResponder(for e: Element) -> Bool {
        e.kind == .textField || e.kind.isFieldInput ? focusedInputElement === e : window?.firstResponder === self
    }

    func takeFirstResponder(for e: Element) -> Bool {
        if e.kind == .textField || e.kind.isFieldInput, let responder = keyFieldResponder(e) ?? materializedInput(e)?.responder {
            window?.makeFirstResponder(responder)
            return false
        }
        if e.kind == .textField, let field = textField(for: e) {
            window?.makeFirstResponder(field)
        } else {
            window?.makeFirstResponder(self)
        }
        return true
    }

    func revealFocused() {
        guard let e = focused else { return }
        LoomFocusTraversal.reveal(e) { ancestor, delta in
            if ancestor.kind == .hscroll { scroll(ancestor, byX: delta) }
            else { scroll(ancestor, by: delta) }
        }
        drawFocusRing(around: e)
    }

    func drawFocusRing(around e: Element) {
        LoomLayerTransaction.begin(animated: false)
        focusRing.borderColor = theme.color(nil, default: "accent").copy(alpha: 0.6)
        if focusRing.superlayer == nil { content.addSublayer(focusRing) }
        focusRing.zPosition = 1000
        placeFocusRing()
        LoomLayerTransaction.commit()
    }

    func placeFocusRing() {
        guard focusRing.superlayer != nil, let e = focused else { return }
        let ring = LoomFocusTraversal.ring(around: e, in: runtime)
        LoomLayerTransaction.begin(animated: false)
        if let ring {
            focusRing.frame = ring.frame
            focusRing.cornerRadius = ring.radius
        }
        focusRing.isHidden = ring == nil
        LoomLayerTransaction.commit()
    }
}
