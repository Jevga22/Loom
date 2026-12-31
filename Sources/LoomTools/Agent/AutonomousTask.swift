import Foundation
import LoomCore

extension LoomAgentTools {
    /// The Rust agent tries the changes and hands back the source to install.
    func task(_ id: String, goal: String, attempts: Int, tokens: Int, args: [String: Any]) throws -> [String: Any] {
        if let problem = host.changeRefusal(id: id) { throw LoomToolError(problem) }
        guard let original = host.source(of: id), host.moduleImporters(of: id) == nil, host.draft(of: id) == nil else {
            throw LoomToolError("Save any draft first and select a screen with source")
        }
        var fields: [String: Any] = ["screen": id, "goal": goal, "budget": attempts, "tokens": tokens]
        fields["path"] = ((host as? LoomDirectoryHost)?.screenURL(id) ?? screenPlace(id)).path
        fields["element"] = args["element"] as? String
        fields["variants"] = args["variants"] as? [[String: Any]]
        var result = try LoomDeveloperTools(trust: host.overrideTrust).runnerTask(fields, source: original, registry: host.overrideLibraries, trust: host.overrideTrust, prelude: fullPrelude, context: previewContext)
        guard let best = result.removeValue(forKey: "accepted") as? String, args["dry_run"] as? Bool != true else { return result }
        guard host.source(of: id) == original, host.draft(of: id) == nil else { throw LoomToolError("Screen changed during task") }
        let written = try host.writeScreen(id: id, source: best, request: goal, from: original)
        result.merge(applied((written.cursor, result["diff"] as? String ?? ""))) { _, new in new }
        result["installed"] = true
        return result
    }
}
