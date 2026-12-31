import Foundation
import LoomCore
@_spi(LoomTools) import LoomUI

extension LoomAgentTools {
    func previewContext(_ dark: Bool) -> LoomUIContext {
        let theme = host.themes.first { $0.theme.isDark == dark }?.theme ?? (dark ? .dark : .light)
        return LoomUIContext(theme: theme, localize: host.context.localize)
    }

    /// Where a screen with no file of its own stands for the runner: nothing is beside it.
    func screenPlace(_ id: String) -> URL { URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent(id + ".loom") }

    func preview(_ document: Document, _ scenario: LoomScenario, _ dark: Bool) throws -> LoomPreviewCheck {
        let context = previewContext(dark)
        let started = ProcessInfo.processInfo.systemUptime
        let session = try LoomDeveloperSession(document, context: context, registry: host.overrideLibraries, scenario: scenario,
                                               diagnostics: nil, recordCalls: true, trust: host.overrideTrust)
        try session.playScenario()
        return LoomPreviewCheck(session.view, started: started)
    }

    func transaction(_ id: String, _ before: String, _ after: String) throws -> [String: Any] {
        let old = try compile(before, id: id, useCurrentSource: true)
        let candidate = try compile(after, id: id, useCurrentSource: false)
        old.symbols?.assignRootFile(id + ".loom")
        candidate.symbols?.assignRootFile(id + ".loom")
        let file = (host as? LoomDirectoryHost)?.screenURL(id)
        let scenario = try file.map { try LoomScenarioFile.load(beside: $0).resolve(nil) } ?? LoomScenario()
        let registry = host.overrideLibraries
        let tools = LoomDeveloperTools(trust: host.overrideTrust)
        var results = [[String: Any]](), failures = [String]()
        var tested = 0
        var notes = [String]()
        for dark in [false, true] {
            try autoreleasepool {
                let prior = try preview(old, scenario, dark)
                let next = try preview(candidate, scenario, dark)
                var result = next.compare(with: prior)
                let name = dark ? "dark" : "light"
                result["theme"] = name
                if result["passed"] as? Bool != true { failures.append(name + " layout or first frame budget") }
                results.append(result)
            }
        }
        if let fixture = file?.deletingPathExtension().appendingPathExtension("test.loom"), FileManager.default.fileExists(atPath: fixture.path) {
            let report = try tools.runnerTest(fixture: fixture, source: after, registry: registry, trust: host.overrideTrust, prelude: fullPrelude, context: previewContext)
            tested = report.tests.count
            failures += report.tests.compactMap { test in test.error.map { test.name + ": " + $0 } }
            notes = report.tests.flatMap { test in (test.notes ?? []).map { test.name + ": " + $0 } }
        }
        let budget = try tools.runnerBudget(screen: file ?? screenPlace(id), source: after, registry: registry, trust: host.overrideTrust, prelude: fullPrelude, context: previewContext)
        failures += budget["regressions"] as? [String] ?? []
        var review: [String: Any] = ["budget": budget, "passed": failures.isEmpty, "failures": Array(failures.prefix(10)), "tests": tested, "previews": results]
        if !notes.isEmpty { review["notes"] = Array(notes.prefix(10)) }
        return review
    }
}
