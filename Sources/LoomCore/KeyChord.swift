public struct LoomKeyChord: Equatable {
    public let key: String
    public let keyCode: UInt16
    public let characters: String
    public let modifiers: LoomModifierFlags

    public init?(_ text: String) {
        let parts = text.lowercased().split(separator: "+").map(String.init)
        guard let key = parts.last, let (keyCode, characters) = Self.named(key) ?? Self.typed(key) else { return nil }
        var modifiers: LoomModifierFlags = []
        for part in parts.dropLast() {
            guard let flag = Self.flags[part] else { return nil }
            modifiers.insert(flag)
        }
        self.key = key
        self.keyCode = keyCode
        self.characters = characters
        self.modifiers = modifiers
    }

    private static let flags: [String: LoomModifierFlags] = ["shift": .shift, "cmd": .command, "ctrl": .control, "option": .option]
    private static let letters = Array("asdfhgzxcv_bqweryt123465_97_80_ou_ip_lj_k____nm")

    private static func typed(_ key: String) -> (UInt16, String)? {
        guard key.count == 1, key != "_", let index = letters.firstIndex(of: Character(key)) else { return nil }
        return (UInt16(index), key)
    }

    private static func named(_ key: String) -> (UInt16, String)? {
        switch key {
        case "tab": return (48, "\t")
        case "space": return (49, " ")
        case "return": return (36, "\r")
        case "enter": return (76, "\r")
        case "escape": return (53, "\u{1b}")
        case "left": return (123, "\u{f702}")
        case "right": return (124, "\u{f703}")
        case "down": return (125, "\u{f701}")
        case "up": return (126, "\u{f700}")
        case "delete": return (51, "\u{7f}")
        case "pageup": return (116, "\u{f72c}")
        case "pagedown": return (121, "\u{f72d}")
        case "home": return (115, "\u{f729}")
        case "end": return (119, "\u{f72b}")
        case "forwarddelete": return (117, "\u{f728}")
        default: return nil
        }
    }
}
