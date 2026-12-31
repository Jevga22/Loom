import Foundation

public struct LoomComponentContract: Codable, Equatable {
    public var name: String
    public var family: String
    public var version: Int
    public var summary: String
    public var parameters: [String]
    public var events: [String: [Int]]
    public var ids: [String]
    public var roles: [String]
    public var sizes: [String: [String: String]]
    public var protected: Bool
    public var variants: [String] = []
    public var sample: String

    public init(name: String, family: String, version: Int, summary: String, parameters: [String], events: [String: [Int]], ids: [String],
                roles: [String], sizes: [String: [String: String]] = [:], protected: Bool = false, sample: String) {
        self.name = name
        self.family = family
        self.version = version
        self.summary = summary
        self.parameters = parameters
        self.events = events
        self.ids = ids
        self.roles = roles
        self.sizes = sizes
        self.protected = protected
        self.sample = sample
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        name = try container.decodeIfPresent(String.self, forKey: .name) ?? ""
        family = try container.decode(String.self, forKey: .family)
        version = try container.decode(Int.self, forKey: .version)
        summary = try container.decode(String.self, forKey: .summary)
        parameters = try container.decode([String].self, forKey: .parameters)
        events = try container.decodeIfPresent([String: [Int]].self, forKey: .events) ?? [:]
        ids = try container.decodeIfPresent([String].self, forKey: .ids) ?? []
        roles = try container.decodeIfPresent([String].self, forKey: .roles) ?? []
        sizes = try container.decodeIfPresent([String: [String: String]].self, forKey: .sizes) ?? [:]
        protected = try container.decodeIfPresent(Bool.self, forKey: .protected) ?? false
        sample = try container.decode(String.self, forKey: .sample)
        variants = try container.decodeIfPresent([String].self, forKey: .variants) ?? []
    }

    public func violation(in document: Document) -> String? {
        violation(in: document, sampleState: [])
    }

    package func violation(in document: Document, sampleState: [StateSlot]) -> String? {
        guard document.state == sampleState, document.sources.isEmpty, document.functions.isEmpty, document.handlers.isEmpty else {
            return "\(name) must be presentation only: no state, sources, handlers or library calls"
        }
        let screen = LoomScreenContract(document)
        for (event, arities) in screen.events.sorted(by: { $0.key < $1.key }) {
            guard let allowed = events[event] else { return "\(name) emits \(event), which its contract doesn't list" }
            guard Set(arities).isSubset(of: allowed) else { return "\(name) emits \(event) with \(arities) arguments, the contract allows \(allowed)" }
        }
        if let missing = ids.first(where: { !screen.ids.contains($0) }) {
            return "\(name) lost the element id \(missing)"
        }
        let found = document.names.roles
        if let missing = roles.first(where: { !found.contains($0) }) {
            return "\(name) lost the accessibility role \(missing)"
        }
        return nil
    }
}
