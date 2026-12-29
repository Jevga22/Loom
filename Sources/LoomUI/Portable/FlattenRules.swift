import CLoomBridge
import Foundation
import LoomCore

enum Flattener {
    static func hasFlatKinds(_ e: Element) -> Bool {
        let known = e.flatKinds
        if known != 0 { return known == 1 }
        let flat = loom_flat_kind(e.kind.rawValue, e.kind == .forEach && e.style.onMove != nil) && e.children.allSatisfy(hasFlatKinds)
        e.flatKinds = flat ? 1 : 2
        return flat
    }

    static func isTextBox(_ e: Element) -> Bool {
        let s = e.style
        guard !e.children.isEmpty, s.background != nil, case .record = s.corners, loom_flat_box_kind(e.kind.rawValue) else { return false }
        return s.opacity == 1 && s.borderWidth == 0 && s.borderSides == .null && s.pathData.isEmpty && onlyText(e)
    }

    private static func onlyText(_ e: Element) -> Bool {
        for c in e.children {
            if c.style.opacity != 1 { return false }
            if c.kind == .text { continue }
            guard c.kind.isTransparent, onlyText(c) else { return false }
        }
        return true
    }

    static func needsOwnLayer(_ s: ElementStyle, isDrawnShape: Bool) -> Bool {
        guard s.needsLayer else { return false }
        if isDrawnShape ? s.hasNonShapeEffects : s.hasEffects { return true }
        if s.animation > 0 || s.glassGroup >= 0 || (!s.transition.isEmpty && s.transition != "none") || s.shadow > 0 || s.pressScale != 1 || s.hoverColor != nil || s.ripple != nil { return true }
        return s.scale != 1 || s.scaleX != 1 || s.scaleY != 1 || s.colorCurve != nil || !s.contentTransition.isEmpty || s.rotation != 0 || s.offsetX != 0 || s.offsetY != 0 || s.zIndex != 0 || s.keyframes != nil || s.flightTargetId != nil || s.rowPin != .null || s.scrollPath != .null
    }

    static func blendsAsGroup(_ child: Element) -> Bool {
        let s = child.style
        return loom_flat_group(child.kind.rawValue, !child.children.isEmpty, s.opacity, s.clip, s.background != nil, s.borderWidth)
    }
}
