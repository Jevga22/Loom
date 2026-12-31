import Foundation
import LoomBridge
import LoomCore

public struct LoomLibraryManifest: Codable {
    struct Function: Codable {
        struct Parameter: Codable {
            let name: String
            let type: String
            let nullable: Bool
        }

        let name: String
        let parameters: [String]
        let parameterDetails: [Parameter]?
        let optional: Int
        let kind: String
        let access: String
        let summary: String
        let permission: String?
        let returnType: String?
        let examples: [String]?
        let sensitive: String?
    }

    let name: String
    let summary: String
    let binding: String?
    let functions: [Function]

    private static let kinds = Dictionary(uniqueKeysWithValues: LoomFunction.Kind.allCases.map { ($0.name, $0) })
    private static let sensitivities = Dictionary(uniqueKeysWithValues: LoomSensitivity.allCases.map { (String(describing: $0), $0) })

    public static func load(_ file: URL) throws -> LoomLibrary {
        try JSONDecoder().decode(Self.self, from: LoomToolRequest.run("library", ["path": file.standardizedFile.path])).library()
    }

    func library() throws -> LoomLibrary {
        let functions = try functions.map { function -> LoomFunction in
            let sensitive = function.sensitive.flatMap { Self.sensitivities[$0] }
            guard function.sensitive == nil || sensitive != nil, let kind = Self.kinds[function.kind],
                  let access = LoomAccess(named: function.access) else { throw LoomBridgeError.failed }
            let types: [String]
            if let details = function.parameterDetails, details.map(\.name) == function.parameters {
                types = details.map { $0.type + ($0.nullable ? "?" : "") }
            } else {
                types = []
            }
            return LoomFunction(function.name, function.parameters, parameterTypes: types, optional: function.optional,
                                kind: kind, access: access, returnType: function.returnType, permission: function.permission,
                                example: function.examples?.first, sensitive: sensitive, summary: function.summary)
        }
        return LoomLibrary(name: name, summary: summary, binding: binding, functions: functions)
    }

    public static func data(_ library: LoomLibrary) throws -> Data {
        let functions = library.functions.map { function -> Function in
            let details = function.parameterTypes.count == function.parameters.count && !function.parameters.isEmpty
                ? zip(function.parameters, function.parameterTypes).map { name, type in
                    Function.Parameter(name: name, type: type.hasSuffix("?") ? String(type.dropLast()) : type, nullable: type.hasSuffix("?"))
                }
                : nil
            return Function(name: function.name, parameters: function.parameters, parameterDetails: details, optional: function.optional,
                            kind: function.kind.name, access: function.access.name, summary: function.summary, permission: function.permission,
                            returnType: function.returnType, examples: function.example.map { [$0] }, sensitive: function.sensitive.map { String(describing: $0) })
        }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        return try encoder.encode(LoomLibraryManifest(name: library.name, summary: library.summary, binding: library.binding, functions: functions))
    }
}
