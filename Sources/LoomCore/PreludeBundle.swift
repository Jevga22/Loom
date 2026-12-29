import CLoomBridge
import Foundation
import LoomBridge

public struct LoomPreludeBundle: Equatable {
    public struct Family: Equatable {
        public var name: String
        public var text: String

        public init(name: String, text: String) {
            self.name = name
            self.text = text
        }
    }

    public static let marker = "//@family "

    public var core: String
    public var families: [Family]

    public init(core: String, families: [Family]) {
        self.core = core
        self.families = families
    }

    public init?(_ text: String) {
        var reply = LoomRustReader((try? loom_screen_inputs(2, text, text.utf8.count).bytes()) ?? [])
        guard let core = reply.text(), let families = reply.items(minimum: 8, { r -> Family? in
            guard let name = r.text(), let text = r.text() else { return nil }
            return Family(name: name, text: text)
        }), reply.isAtEnd else { return nil }
        self.init(core: core, families: families)
    }

    public var text: String {
        var out = core
        for family in families {
            out += "\n" + Self.marker + family.name + "\n" + family.text
        }
        return out
    }
}

public enum LoomPreludeNames {
    public static func declared(in text: String) -> [String] { names(3, text) }

    public static func identifiers(in text: String) -> Set<String> { Set(words(in: text)) }

    package static func words(in text: String) -> [String] { names(4, text) }

    private static func names(_ mode: UInt64, _ text: String) -> [String] {
        var reply = LoomRustReader((try? loom_screen_inputs(mode, text, text.utf8.count).bytes()) ?? [])
        return reply.items(minimum: 4) { $0.text() } ?? []
    }
}

public struct LoomPreludeChanges {
    public let changed: Set<String>
    private let reaching: Set<String>?

    public init(base: String, prelude: String) {
        let input = "\(base.utf8.count)\n" + base + prelude
        var reply = LoomRustReader((try? loom_screen_inputs(5, input, input.utf8.count).bytes()) ?? [])
        changed = Set(reply.items(minimum: 4) { $0.text() } ?? [])
        reaching = reply.items(minimum: 4) { $0.text() }.map(Set.init)
    }

    public var isEmpty: Bool { reaching != nil && changed.isEmpty }

    public func affects(_ source: String) -> Bool {
        guard let reaching else { return true }
        return !reaching.isEmpty && LoomPreludeNames.words(in: source).contains(where: reaching.contains)
    }
}
