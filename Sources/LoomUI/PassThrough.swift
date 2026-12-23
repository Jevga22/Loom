import AppKit
import LoomCore

extension LoomView: LoomPaintedHitHost {}

extension LoomView {
    private func overflowingChildHit(_ point: NSPoint) -> NSView? {
        guard !childDocuments.isEmpty else { return nil }
        for control in natives.values {
            guard let control = control as? LoomChildDocumentControl, control.drawsOutsideFrame, control.hitPolicy != .none else { continue }
            let child = control.child
            guard let host = child.superview, !child.isHiddenOrHasHiddenAncestor else { continue }
            let inHost = host.convert(point, from: superview)
            guard !child.frame.contains(inHost) else { continue }
            let local = child.convert(inHost, from: host)
            for sub in child.subviews.reversed() where !sub.isHidden {
                if let hit = sub.hitTest(local) { return hit }
            }
            if control.hitPolicy == .view, child.interactiveElement(at: local) != nil { return child }
        }
        return nil
    }

    public override func hitTest(_ point: NSPoint) -> NSView? {
        if let hostHitTest { return hostHitTest(point) { defaultHitTest(point) } }
        return defaultHitTest(point)
    }

    private func defaultHitTest(_ point: NSPoint) -> NSView? {
        if let allowsHitTest, !allowsHitTest(convert(point, from: superview)) { return nil }
        if let hitTestRegions {
            guard let superview, !isHidden else { return nil }
            let local = convert(point, from: superview)
            guard hitTestRegions.contains(where: { $0.contains(local) }) else { return unhandledHit(at: point) }
        }
        if let claimsHitBeforeSubviews, !isHiddenOrHasHiddenAncestor {
            let local = convert(point, from: superview)
            if bounds.contains(local), claimsHitBeforeSubviews(local) { return self }
        }
        if passesThroughNonInteractive {
            guard !isHiddenOrHasHiddenAncestor else { return nil }
            let local = convert(point, from: superview)
            return bounds.contains(local) && interactiveElement(at: local) != nil ? self : unhandledHit(at: point)
        }
        if let overflowing = overflowingChildHit(point) { return overflowing }
        let view = resolveNativeHit(super.hitTest(point), point: point, root: self, rootHit: self)
        if passesThroughUnpainted, view === self, !takesClick(at: convert(point, from: superview)) {
            return unhandledHit(at: point)
        }
        return view ?? unhandledHit(at: point)
    }

    func resolveNativeHit(_ hit: NSView?, point: NSPoint, root: NSView, rootHit: NSView?) -> NSView? {
        guard var current = hit, current !== root, !natives.isEmpty else { return hit }
        var skips = 0
        while let skipped = passingNative(owning: current, root: root, point: point) {
            skips += 1
            guard skips <= 16, let below = nativeHit(below: skipped, point: point, root: root, rootHit: rootHit) else { return skips > 16 ? nil : rootHit }
            if below === root || below === rootHit || below === self { return below }
            current = below
        }
        return current
    }

    private func passingNative(owning hit: NSView, root: NSView, point: NSPoint) -> NSView? {
        var candidate: NSView? = hit
        while let view = candidate, view !== root {
            for (id, control) in natives where control.view === view {
                if passesHits(control, id: id) || (root === self && clippedAway(id, point: point)) { return view }
                return control.hitPolicy == .subviews && hit === view ? view : nil
            }
            candidate = view.superview
        }
        return nil
    }

    private func clippedAway(_ id: ObjectIdentifier, point: NSPoint) -> Bool {
        guard !clipOwners.isEmpty, let owners = clipOwners[id], !owners.isEmpty, let e = renderer.controls[id] else { return false }
        let local = convert(point, from: superview)
        var ancestor = e.parent
        while let candidate = ancestor {
            ancestor = candidate.parent
            guard owners.contains(ObjectIdentifier(candidate)), let rect = renderer.layerFrameInRoot(candidate) else { continue }
            let radius = min(candidate.style.cornerRadius, min(rect.width, rect.height) / 2)
            let inside = radius > 0 ? CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil).contains(local) : rect.contains(local)
            if !inside { return true }
        }
        return false
    }

    private func passesHits(_ control: LoomNativeControl, id: ObjectIdentifier) -> Bool {
        control.hitPolicy == .none
    }

    private func nativeHit(below skipped: NSView, point: NSPoint, root: NSView, rootHit: NSView?) -> NSView? {
        let outer = root.superview
        var child = skipped
        while let parent = child.superview {
            let local = outer.map { parent.convert(point, from: $0) } ?? parent.convert(point, from: nil)
            if let index = parent.subviews.firstIndex(where: { $0 === child }) {
                for sibling in parent.subviews[..<index].reversed() {
                    if let found = sibling.hitTest(local) { return found }
                }
            }
            if parent === root { return rootHit }
            if let raised = parent as? LoomRaisedView, let owner = raised.owner, !raised.isHidden {
                if owner.renderer.raisedHit(local, in: raised.content) { return owner }
            }
            child = parent
        }
        return nil
    }

    private func unhandledHit(at point: CGPoint) -> NSView? {
        guard let claimsUnhandledHit, let superview, !isHiddenOrHasHiddenAncestor else { return nil }
        return claimsUnhandledHit(convert(point, from: superview)) ? self : nil
    }

    public func takesClick(at p: CGPoint) -> Bool {
        if let background = content.backgroundColor, background.alpha > 0 { return true }
        return hit(runtime.root, p) { LoomView.stopsClick($0, interactive: isInteractive) } != nil
    }
}
