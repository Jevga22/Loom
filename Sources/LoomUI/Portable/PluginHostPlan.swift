import Foundation
import LoomCore

public struct LoomPluginNeeds: OptionSet {
    public let rawValue: UInt8

    public init(rawValue: UInt8) {
        self.rawValue = rawValue
    }

    public static let transforms = LoomPluginNeeds(rawValue: 1)
    public static let hitMapping = LoomPluginNeeds(rawValue: 2)
}

enum LoomPluginHostPlan {
    static func keyName(keyCode: UInt16, charactersIgnoringModifiers: String?) -> String {
        switch keyCode {
        case 123: return "left"
        case 124: return "right"
        case 125: return "down"
        case 126: return "up"
        case 49: return "space"
        case 36, 76: return "return"
        case 53: return "escape"
        case 48: return "tab"
        case 51: return "delete"
        default: return (charactersIgnoringModifiers ?? "").lowercased()
        }
    }

    static func orderedByRenderOrder<T>(_ items: [T], order: (T) -> Int) -> [T] {
        guard items.count > 1, items.contains(where: { order($0) != 100 }) else {
            return items
        }
        return items
            .enumerated()
            .sorted { (order($0.element), $0.offset) < (order($1.element), $1.offset) }
            .map(\.element)
    }

    static func belongs<Node: AnyObject>(_ node: Node, to root: Node, parent: (Node) -> Node?) -> Bool {
        var ancestor: Node? = node
        while let current = ancestor {
            if current === root { return true }
            ancestor = parent(current)
        }
        return false
    }
}
