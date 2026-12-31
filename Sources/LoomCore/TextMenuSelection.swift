public enum LoomTextMenuKind: Equatable {
    case anywhere, linksOrSelection

    public static func of(_ element: Element, hasLinks: () -> Bool) -> Self? {
        guard element.kind == .text, !element.style.hidden else { return nil }
        func inheritsLink() -> Bool {
            guard hasLinks() else { return false }
            var parent = element.parent
            while let current = parent { if current.style.onLink != nil { return true }; parent = current.parent }
            return false
        }
        return element.style.onLink != nil || inheritsLink() ? .anywhere : element.style.selectable ? .linksOrSelection : nil
    }
}
