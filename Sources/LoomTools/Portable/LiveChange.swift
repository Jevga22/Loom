import CLoomBridge
import Foundation
import LoomBridge

struct LoomLiveRules {
    let watch: LoomBridgeObject?
    let themePath: String?
    let preludePath: String?
    let librariesPath: String?
    let preludeFamiliesDirectory: String?

    func read<T: Decodable>(_ type: T.Type, _ action: String, _ fields: [String: Any]) throws -> T {
        var request = fields
        request["action"] = action
        request["watch"] = watch?.id
        request["theme"] = themePath
        request["prelude"] = preludePath
        request["libraries"] = librariesPath
        request["families"] = preludeFamiliesDirectory
        return try JSONDecoder().decode(type, from: LoomToolRequest.run("live", request))
    }

    func input(_ action: String, _ fields: [String: Any], bytes: Data? = nil) throws -> [UInt8] {
        var request = fields
        request["action"] = action
        request["watch"] = watch?.id
        var input = try Array(JSONSerialization.data(withJSONObject: request))
        if let bytes {
            input.append(0)
            input.append(contentsOf: bytes)
        }
        return try loom_cli_request(4, input, input.count).bytes()
    }

    struct Effects: Decodable {
        let reloadsPrelude: Bool
        let reloadsLibraries: Bool
        let reloadsAppearance: Bool
        let reloadsMocks: Bool
    }

    struct Plan: Decodable {
        let index: [String: String]?
        let notifications: [String]
        let compile: Set<String>
        let retry: Set<String>
    }
}
