import CLoomBridge
import Foundation
import LoomCore

enum LoomAccessibilityPart: Equatable {
    case nothing, ownParts, native, scrollArea, item(LoomAccessibilityRole, holdsChildren: Bool), pages, children
}

extension LoomAccessibilityHost {
    func accessibilityPart(of e: Element, isOffered: () -> Bool = { true }) -> LoomAccessibilityPart {
        let role = e.style.accessibilityRole
        let kind = e.kind.rawValue, hidden = e.style.hidden || role == "none"
        let first = loom_access_part(kind, hidden, role == "sensitive", readsSensitive, !hidden && hasOwnParts(e),
                                     !hidden && hasNativeView(e), e.isScrollArea && role.isEmpty, runtime.hasPagers && e.isPager)
        if first == 0 { return .nothing }
        if first == 1, e.kind == .segments { return .ownParts }
        guard isOffered() else { return .nothing }
        switch first {
        case 1: return .ownParts
        case 2: return .native
        case 3: return .scrollArea
        case let code:
            if let spoken = accessibilityRole(for: e) { return .item(spoken, holdsChildren: LoomAccessibilityRole.exposesChildren(named: role)) }
            return code == 5 ? .pages : .children
        }
    }
}

enum LoomAccessibilityReveal {
    static func scroll(to e: Element, everywhere: Bool, isAttached: () -> Bool, _ move: (Element, CGFloat) -> Void) {
        var parent = e.layoutParent
        while let ancestor = parent {
            if everywhere, !isAttached() { return }
            if ancestor.kind.isScroll {
                let frame = LoomFocusTraversal.absoluteFrame(e), viewport = LoomFocusTraversal.absoluteFrame(ancestor)
                let isStrip = ancestor.kind == .hscroll
                let distance = isStrip
                    ? loom_access_distance(frame.minX, frame.maxX, viewport.minX, viewport.maxX)
                    : loom_access_distance(frame.minY, frame.maxY, viewport.minY + ancestor.contentInsetTop, viewport.maxY - ancestor.contentInsetBottom)
                if !distance.isNaN { move(ancestor, distance) }
                if !isStrip, !everywhere { return }
            }
            parent = ancestor.layoutParent
        }
    }
}
