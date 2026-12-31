import Foundation

public struct LoomScreenContract: Codable, Equatable {
    public let version: Int
    public let states: [String: String]
    public let handlers: [String: Int]
    public let events: [String: [Int]]
    public let ids: [String]

    public init(_ document: Document) {
        version = document.meta["contractVersion"]?.asInt ?? 1
        var states = [String: String]()
        for slot in document.state {
            switch slot.initial {
            case .null: states[slot.name] = "any"
            case .bool: states[slot.name] = "bool"
            case .int, .double: states[slot.name] = "number"
            case .string: states[slot.name] = "string"
            case .list: states[slot.name] = "list"
            case .record: states[slot.name] = "record"
            case .spans: states[slot.name] = "spans"
            }
        }
        self.states = states
        handlers = Dictionary(document.handlers.map { ($0.name, $0.parameters) }, uniquingKeysWith: { first, _ in first })
        var signals = [String: Set<Int>]()
        for (name, count) in document.names.events { signals[name, default: []].insert(count) }
        events = signals.mapValues { $0.sorted() }
        ids = document.names.ids.sorted()
    }

    public var hostEvents: [String: [Int]] {
        events.filter { handlers[$0.key] == nil }
    }

    public func accepts(_ candidate: LoomScreenContract) -> Bool {
        version == candidate.version && hostEvents == candidate.hostEvents &&
        states.allSatisfy { key, kind in
            guard let actual = candidate.states[key] else { return false }
            return kind == "any" || kind == actual
        } && handlers.allSatisfy { candidate.handlers[$0.key] == $0.value } &&
        Set(ids).isSubset(of: candidate.ids)
    }
}
