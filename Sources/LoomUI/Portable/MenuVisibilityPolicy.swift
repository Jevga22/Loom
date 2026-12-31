import LoomCore
import Foundation

public enum LoomContextMenuKeyEquivalent: String {
    case none = "", cmds = "⌘S", cmdc = "⌘C", cmde = "⌘E", cmdr = "⌘R"
}

enum LoomMenuVisibilityPolicy {
    static func isShown<Item>(_ items: [Item], excluding names: [String],
                              presenter: (Item) -> (closed: Bool, name: String?)?) -> Bool {
        items.contains { item in
            guard let active = presenter(item) else { return false }
            return !active.closed && !(active.name.map(names.contains) ?? false)
        }
    }

    static func title(_ title: String, removeTail: Bool) -> String {
        removeTail && title.count > 30 ? String(title.prefix(30)) + "…" : title
    }

    static func equal<State: Equatable>(_ title: String, _ state: State, to otherTitle: String, _ otherState: State) -> Bool {
        title == otherTitle && state == otherState
    }
}
