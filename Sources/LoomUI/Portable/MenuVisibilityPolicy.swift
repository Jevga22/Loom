import Foundation

public enum LoomContextMenuKeyEquivalent: String {
    case none = ""
    case cmds = "⌘S"
    case cmdc = "⌘C"
    case cmde = "⌘E"
    case cmdr = "⌘R"
}

enum LoomMenuVisibilityPolicy {
    static func isShown<Item>(_ items: [Item], excluding names: [String],
                              presenter: (Item) -> (closed: Bool, name: String?)?) -> Bool {
        items.contains { item in
            guard let active = presenter(item), !active.closed else { return false }
            return active.name.map { !names.contains($0) } ?? true
        }
    }

    static func visibleBounds(betterInside: Bool, isFullScreen: Bool, ownerFrame: @autoclosure () -> CGRect,
                              screenVisibleFrame: @autoclosure () -> CGRect) -> CGRect {
        betterInside || isFullScreen ? ownerFrame() : screenVisibleFrame()
    }

    static func title(_ title: String, removeTail: Bool) -> String {
        removeTail && title.count > 30 ? String(title.prefix(30)) + "…" : title
    }

    static func equal<State: Equatable>(_ title: String, _ state: State, to otherTitle: String, _ otherState: State) -> Bool {
        title == otherTitle && state == otherState
    }
}
