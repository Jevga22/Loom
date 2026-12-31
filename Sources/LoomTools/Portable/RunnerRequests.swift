import Foundation
@_spi(LoomTools) import LoomCore
@_spi(LoomTools) @_spi(LoomDesktop) import LoomUI

/// The same questions put to the Rust runner in loom-bridge, which holds it with the feature
/// `page-tests`. `source` is the text of the screen under test, and the functions of `registry`
/// written in Swift are asked on this thread as the page calls them, and so are the translations,
/// formats and text sizes of `context`, the one of a light or of a dark scenario.
public extension LoomDeveloperTools {
    /// The tests of `fixture`, run on `source` with the scenarios beside the fixture.
    func runnerTest(fixture: URL, source: String, registry: LoomLibraries, trust: LoomTrust = .app,
                    invoke: Value? = nil, filter: String? = nil, prelude: String? = nil,
                    context: ((Bool) -> LoomUIContext)? = nil) throws -> LoomTestReport {
        var fields: [String: Any] = ["path": fixture.path]
        fields["invoke"] = invoke?.json
        fields["filter"] = filter
        return try testReport(fields, source: source, registry: registry, trust: trust, prelude: prelude, context: context)
    }

    /// What `screen`, with the text `source`, costs in one scenario against its budget.
    func runnerBudget(screen: URL, source: String, registry: LoomLibraries, trust: LoomTrust = .app,
                      scenario: String? = nil, prelude: String? = nil, context: ((Bool) -> LoomUIContext)? = nil) throws -> [String: Any] {
        var fields: [String: Any] = ["path": screen.path]
        fields["scenario"] = scenario
        let report = try run("measureBudget", fields, source: source, registry: registry, trust: trust, prelude: prelude, context: context)
        guard let budget = try JSONSerialization.jsonObject(with: report) as? [String: Any] else { throw LoomToolError("The budget report could not be read") }
        return budget
    }
}

extension LoomDeveloperTools {
    func testReport(_ fields: [String: Any], source: String?, registry: LoomLibraries, trust: LoomTrust,
                    prelude: String?, context: ((Bool) -> LoomUIContext)?) throws -> LoomTestReport {
        let report = try run("test", fields, source: source, registry: registry, trust: trust, prelude: prelude, context: context)
        return try JSONDecoder().decode(LoomTestReport.self, from: report)
    }

    /// `loom_task` on `source`. A change that reaches the goal comes back as `accepted`.
    func runnerTask(_ fields: [String: Any], source: String, registry: LoomLibraries, trust: LoomTrust,
                    prelude: String?, context: ((Bool) -> LoomUIContext)?) throws -> [String: Any] {
        let report = try run("task", fields, source: source, registry: registry, trust: trust, prelude: prelude, context: context)
        guard let result = try JSONSerialization.jsonObject(with: report) as? [String: Any] else { throw LoomToolError("The task report could not be read") }
        return result
    }

    private func run(_ operation: String, _ fields: [String: Any], source: String?, registry: LoomLibraries,
                     trust: LoomTrust, prelude: String?, context: ((Bool) -> LoomUIContext)?) throws -> Data {
        var request = try LoomToolRequest.environment(registry, prelude: prelude ?? profile.prelude ?? "")
        request.merge(fields) { _, new in new }
        request["source"] = source
        request["strings"] = strings
        request["trust"] = trust == .app ? "app" : trust == .user ? "user" : "untrusted"
        if let root, let themes = profile.tooling.themeDirectory { request["themes"] = root.appendingPathComponent(themes).path }
        let hosts = [false, true].map { dark in
            var scenario = LoomScenario()
            scenario.theme = dark ? "dark" : nil
            let page = context?(dark) ?? self.context(for: scenario)
            let host = LoomFunctionHost(libraries: registry, environment: page.makeEnvironment(), text: TextSystem(theme: page.theme))
            host.imageSizes = { name in
                let scale = page.theme.resolvedImageScale(fallback: 2)
                return page.theme.images?(name).map { CGSize(width: CGFloat($0.width) / scale, height: CGFloat($0.height) / scale) }
            }
            return host
        }
        request["host"] = hosts[0].id.map { Int($0) }
        request["darkHost"] = hosts[1].id.map { Int($0) }
        request["measures"] = hosts[0].measures
        return try withExtendedLifetime(hosts) { try LoomToolRequest.run(operation, request) }
    }
}
