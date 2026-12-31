import Foundation

public struct LoomScreenHeader: Codable, Equatable {
    public let id: String
    public let requires: [String]
    public let libraries: [String]

    public init(id: String, requires: [String] = [], libraries: [String] = []) {
        self.id = id
        self.requires = requires
        self.libraries = libraries
    }

    public init(id: String, meta: LoomRecord) {
        func names(_ key: String) -> [String] { meta[key]?.asList?.compactMap(\.asString) ?? [] }
        self.init(id: id, requires: names("requires"), libraries: names("libraries"))
    }

    private enum CodingKeys: String, CodingKey { case id, requires, libraries }

    public init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        try self.init(id: values.decode(String.self, forKey: .id),
                      requires: values.decodeIfPresent([String].self, forKey: .requires) ?? [],
                      libraries: values.decodeIfPresent([String].self, forKey: .libraries) ?? [])
    }

    public func encode(to encoder: Encoder) throws {
        var values = encoder.container(keyedBy: CodingKeys.self)
        try values.encode(id, forKey: .id)
        if !requires.isEmpty { try values.encode(requires, forKey: .requires) }
        if !libraries.isEmpty { try values.encode(libraries, forKey: .libraries) }
    }

    public var requiresAccount: Bool { requires.contains("account") }

    public func isSatisfied(hasAccount: Bool, state: [String: Value]) -> Bool {
        requires.allSatisfy { $0 == "account" ? hasAccount : state[$0].map { !$0.isNull } ?? false }
    }

    public static let manifestName = "screens.json"

    public static func manifest(_ headers: [LoomScreenHeader]) throws -> Data {
        let encoder = JSONEncoder()
        if #available(macOS 10.13, iOS 11, tvOS 11, watchOS 4, *) { encoder.outputFormatting = .sortedKeys }
        return try encoder.encode(headers.sorted { $0.id < $1.id })
    }

    public static func headers(manifest: Data) throws -> [LoomScreenHeader] {
        try JSONDecoder().decode([LoomScreenHeader].self, from: manifest)
    }
}

public extension Document {
    static var openingMetaHandler: String { "openingMeta" }

    func openingMeta(state: [String: Value], environment: @autoclosure () -> LoomEnvironment? = nil) -> [String: Value] {
        let facts = nodeFacts
        guard !facts.opening.isEmpty else { return [:] }
        let slots = self.state.map { state[$0.name] ?? $0.initial }
        let environment = environment()
        var meta: [String: Value] = [:]
        for (key, expression) in facts.opening {
            var work = 0
            meta[key] = VM.eval(facts.program, index: expression, slots: slots, locals: [], env: environment, work: &work)
        }
        return meta
    }
}
