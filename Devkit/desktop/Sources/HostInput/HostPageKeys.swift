#if os(Linux) || os(Windows)
package final class HostPageKeys {
    private static let left = "key left by the page "
    private let offers: (_ name: String, _ modifiers: UInt32) -> Bool
    private var pressed: [String: UInt32] = [:]

    package init(offers: @escaping (_ name: String, _ modifiers: UInt32) -> Bool) { self.offers = offers }

    package static func script(channel: String) -> String {
        """
        (() => {
            const channel = \(channel);
            if (!channel) return;
            const send = channel.postMessage.bind(channel), later = setTimeout;
            addEventListener("keydown", event => {
                if (event.isTrusted && event.ctrlKey && !event.altKey) later(() => event.defaultPrevented || send("\(left)" + event.keyCode));
            }, true);
        })();
        """
    }

    package static func name(of key: UInt32) -> String? { key == 27 ? "escape" : shortcut(key) }

    private static func shortcut(_ key: UInt32) -> String? {
        "0123456789DEFGHJKLMNOPQRSTW".first { $0.asciiValue.map(UInt32.init) == key }?.lowercased()
    }

    package func takes(_ name: String, modifiers: UInt32) -> Bool {
        if modifiers & 6 == 2 { pressed[name] = modifiers }
        return modifiers & 6 == 0 && name == "escape" && offers(name, modifiers)
    }

    package func hears(_ message: String) -> Bool {
        guard message.hasPrefix(Self.left) else { return false }
        if let name = UInt32(message.dropFirst(Self.left.count)).flatMap(Self.shortcut), let modifiers = pressed.removeValue(forKey: name) { _ = offers(name, modifiers) }
        return true
    }
}
#endif
