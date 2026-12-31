import CLoomBridge
import Foundation

public struct LoomMenuEntry {
    public var title: String, enabled: Bool, separator: Bool, key: String
    public var submenu: [LoomMenuEntry], data: Value, id = Value.null, menuHeightLimit: CGFloat?
    public var hovers: Bool, source: AnyObject?, inert = false, picksWithSubmenu = false
    public var loadSubmenu: ((@escaping ([LoomMenuEntry]) -> Void) -> Void)?

    public init(title: String, enabled: Bool = true, separator: Bool = false, key: String = "", submenu: [LoomMenuEntry] = [], data: Value = .null, hovers: Bool = false, source: AnyObject? = nil, loadSubmenu: ((@escaping ([LoomMenuEntry]) -> Void) -> Void)? = nil) {
        (self.title, self.enabled, self.separator, self.key) = (title, enabled, separator, key)
        (self.submenu, self.data, self.hovers, self.source, self.loadSubmenu) = (submenu, data, hovers, source, loadSubmenu)
    }

    package var menuFlags: UInt8 {
        var bits: UInt8 = separator ? 1 : 0
        if inert { bits |= 2 }
        if enabled { bits |= 4 }
        if hasSubmenu { bits |= 8 }
        if picksWithSubmenu { bits |= 16 }
        if hovers { bits |= 32 }
        return bits
    }

    public var selectable: Bool { !separator && !inert }

    public var hasSubmenu: Bool { !submenu.isEmpty || loadSubmenu != nil }

    package var titleWithoutEmoji: String { title.filter { $0.isASCII || !$0.unicodeScalars.contains(where: \.properties.isEmoji) } }
    public var searchable: String { titleWithoutEmoji.lowercased().trimmingCharacters(in: .whitespacesAndNewlines) }

    public static func purify(_ entries: [LoomMenuEntry]) -> [LoomMenuEntry] {
        var kept = [UInt8](repeating: 0, count: entries.count)
        guard loom_menu_purify(entries.map { $0.separator ? 1 : 0 }, entries.count, &kept) else { return [] }
        return entries.indices.compactMap { i in
            guard kept[i] != 0 else { return nil }
            var entry = entries[i]
            if !entry.submenu.isEmpty { entry.submenu = purify(entry.submenu) }
            return entry
        }
    }
}

public enum LoomMenuNavigation {
    private static func matching(_ entries: [LoomMenuEntry], kind: UInt8, test: (LoomMenuEntry) -> Bool) -> Int? {
        let rows = entries.map { $0.menuFlags | (test($0) ? 64 : 0) }
        let row = loom_menu_match(rows, rows.count, kind, -1, false, true)
        return row < 0 ? nil : row
    }

    public static func search(_ entries: [LoomMenuEntry], query: String, enabledOnly: Bool = false) -> Int? {
        let query = query.lowercased()
        return matching(entries, kind: enabledOnly ? 1 : 0) { $0.searchable.hasPrefix(query) }
    }

    public static func keyEquivalent(_ entries: [LoomMenuEntry], key: String) -> Int? {
        return matching(entries, kind: 2) { $0.key == key }
    }

    package struct ReturnKey {
        package let prefix: String
        package init(control: Bool, option: Bool, shift: Bool, command: Bool) {
            prefix = (control ? "⌃" : "") + (option ? "⌥" : "") + (shift ? "⇧" : "") + (command ? "⌘" : "")
        }
        package init(_ flags: LoomModifierFlags) {
            self.init(control: flags.contains(.control), option: flags.contains(.option), shift: flags.contains(.shift), command: flags.contains(.command))
        }
        package func label(for key: String) -> String? { key == "\r" ? prefix + "↩" : key == "\u{3}" ? prefix + "⌤" : nil }
    }

    package static func shortcut(_ characters: String, code: UInt16, command: Bool) -> String? {
        guard command else { return nil }
        if let first = characters.unicodeScalars.first?.value, (33...126).contains(first) { return characters.utf8.count == 1 ? ["s": "⌘S", "c": "⌘C", "e": "⌘E", "r": "⌘R"][characters.lowercased()] : nil }
        return [1: "⌘S", 8: "⌘C", 14: "⌘E", 15: "⌘R"][code]
    }
    package static func typed(_ characters: String) -> String {
        let bytes = Array(characters.utf8), span = loom_menu_typed(bytes, bytes.count)
        return span.end > span.start ? String(decoding: bytes[span.start..<span.end], as: UTF8.self) : ""
    }
}
