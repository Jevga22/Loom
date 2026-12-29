import Foundation
import LoomCore

private struct LayoutGoal: Decodable {
    let rule: String
    let options: [[[String: String]]]
}

extension LoomAgentTools {
    func task(_ id: String, goal: String, attempts: Int, tokens: Int, args: [String: Any]) throws -> [String: Any] {
        typealias Row = [String: Any]
        typealias Edit = [String: String]
        guard (1...12).contains(attempts), (256...64000).contains(tokens) else { throw LoomToolError("Use 1–12 attempts and 256–64000 tokens") }
        if let problem = host.changeRefusal(id: id) { throw LoomToolError(problem) }
        guard let original = host.source(of: id), host.moduleImporters(of: id) == nil, host.draft(of: id) == nil else {
            throw LoomToolError("Save any draft first and select a screen with source")
        }
        let element = args["element"] as? String
        func plan(_ fields: Row) throws -> LayoutGoal {
            var request = fields
            request["goal"] = goal
            request["element"] = element
            return try JSONDecoder().decode(LayoutGoal.self, from: LoomToolRequest.run("layoutTask", request))
        }
        let objective = try plan(["variants": args["variants"] as? [Row] ?? []])
        var options = objective.options
        func findings(_ check: LoomPreviewCheck) -> [Row] {
            check.issues.filter { $0["rule"] as? String == objective.rule && (element == nil || $0["element"] as? String == element) }
        }
        var transcript = [Row]()
        var cost = goal.utf8.count + 240
        var best = original
        var initial = 0, remaining = 0
        func report(_ stop: String) -> Row {
            ["stop": stop, "rule": objective.rule, "before": initial, "remaining": remaining, "installed": false,
             "transcript": transcript, "tokens": min(tokens, (cost + 2) / 3)]
        }
        guard cost <= tokens * 3 else { return report("tokens") }
        let document = try compile(original, id: id, useCurrentSource: true)
        document.symbols?.assignRootFile(id + ".loom")
        let file = (host as? LoomDirectoryHost)?.screenURL(id)
        let scenario = try file.map { try LoomScenarioFile.load(beside: $0).resolve(nil) } ?? LoomScenario()
        var issues = try [false, true].flatMap { dark in
            try autoreleasepool { findings(try preview(document, scenario, dark)) }
        }
        initial = issues.count
        remaining = initial
        guard initial > 0 else { return report("satisfied") }
        var tried = Set<Data>()
        for step in 1...attempts {
            guard !issues.isEmpty else { break }
            if options.isEmpty {
                options = try plan(["id": id, "issues": Array(issues.prefix(64))]).options
            }
            var choice: [Edit]?
            while !options.isEmpty {
                let proposed = options.removeFirst()
                let bytes = try JSONSerialization.data(withJSONObject: proposed, options: [.sortedKeys])
                guard tried.insert(bytes).inserted else { continue }
                guard cost + bytes.count + 160 <= tokens * 3 else { return report("tokens") }
                choice = proposed
                break
            }
            guard let edits = choice else { return report("noProgress") }
            var entry: Row = ["step": step, "edits": edits, "before": remaining, "decision": "discard"]
            var next = [Row](), accepted: String?
            var lostTarget = false
            do {
                let source = try Self.apply(edits, to: best)
                let checked = try check(source, id: id)
                if let error = checked["errors"] ?? checked["contract"] {
                    entry["failure"] = String(String(describing: error).prefix(240))
                } else {
                    let review = try transaction(id, original, source) { frame in
                        next += findings(frame)
                        if let element, !frame.rows.contains(where: { ($0["id"] as? String ?? $0["path"] as? String) == element && $0["visible"] as? Bool == true }) { lostTarget = true }
                    }
                    entry["tests"] = review["tests"]
                    entry["remaining"] = next.count
                    entry["passed"] = review["passed"]
                    if review["passed"] as? Bool != true {
                        entry["failures"] = review["failures"]
                        let previews = review["previews"] as? [Row] ?? []
                        entry["findings"] = Array(previews.flatMap { $0["newFindings"] as? [Row] ?? [] }.prefix(3))
                    } else if lostTarget {
                        entry["failure"] = "Target disappeared"
                    } else if next.count < remaining {
                        accepted = source
                        entry["decision"] = next.isEmpty ? "accept" : "stage"
                    } else { entry["failure"] = "No improvement" }
                }
            } catch {
                entry["failure"] = String(String(describing: error).prefix(240))
            }
            let bytes = try JSONSerialization.data(withJSONObject: entry).count
            guard cost + bytes <= tokens * 3 else { return report("tokens") }
            cost += bytes
            transcript.append(entry)
            guard let accepted else { continue }
            best = accepted
            remaining = next.count
            issues = next
            tried.removeAll()
            options.removeAll()
            guard remaining == 0 else { continue }
            let diff = LoomPortableAST.shortDiff(from: original, to: best, name: id)
            guard cost + diff.utf8.count <= tokens * 3 else { return report("tokens") }
            cost += diff.utf8.count
            var result = report("success")
            result["diff"] = diff
            guard args["dry_run"] as? Bool != true else { return result }
            guard host.source(of: id) == original, host.draft(of: id) == nil else { throw LoomToolError("Screen changed during task") }
            try host.writeScreen(id: id, source: best, request: goal)
            result.merge(applied(id, diff: diff)) { _, new in new }
            result["installed"] = true
            return result
        }
        return report("budget")
    }
}
