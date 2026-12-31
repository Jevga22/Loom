import Foundation
import LoomCore

private extension LoomMenuNavigation.ReturnKey {
    init?(_ event: LoomInputEvent) {
        guard event.eventKind == .keyDown, event.keyCode == 36 || event.keyCode == 76 else { return nil }
        self.init(event.eventModifiers)
    }
}

extension LoomMenuNavigation {
    public static func returnKeyEquivalent(key: String, modifiers: LoomModifierFlags) -> String? {
        ReturnKey(modifiers).label(for: key)
    }

    public static func keyEquivalent(for event: LoomInputEvent) -> String? {
        let command = event.eventModifiers.intersection([.command, .shift, .option, .control]) == .command
        return shortcut((event.characters ?? "").lowercased(), code: event.keyCode, command: command)
    }
}

extension LoomMenuKeyPress {
    init(_ event: LoomInputEvent) {
        self.init(key: LoomKeyNames.navigation(event.keyCode), characters: event.characters ?? "", command: event.eventModifiers.contains(.command), isRepeat: event.isARepeat,
                  returnKey: LoomMenuNavigation.ReturnKey(event), shortcut: LoomMenuNavigation.keyEquivalent(for: event))
    }
}

extension LoomMenuEventPolicy.EventKind {
    private static let kinds: [LoomEventKind] = [.primaryDown, .secondaryDown, .otherDown, .primaryUp, .secondaryUp, .moved, .entered, .exited, .scroll]
    init(_ event: LoomInputEvent) { self = event.eventKind == .keyDown ? .keyDown(event.keyCode) : Self.kinds.firstIndex(of: event.eventKind).map { Self(code: UInt32($0)) } ?? .other }
}
