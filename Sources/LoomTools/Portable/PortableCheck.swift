import Foundation
import LoomCompiler
@_spi(LoomTools) import LoomCore
@_spi(LoomTools) import LoomUI

public struct LoomCheckIssue: Equatable {
    public let file: String
    public let line: Int?
    public let column: Int?
    public let severity: String
    public let message: String
    public let fix: LoomSourceFix?

    public init(file: String, line: Int? = nil, column: Int? = nil, severity: String, message: String, fix: LoomSourceFix? = nil) {
        self.file = file
        self.line = line
        self.column = column
        self.severity = severity
        self.message = message
        self.fix = fix
    }

    public init(_ failure: LoomCompilationFailure, file: String, severity: String) {
        self.init(file: failure.file ?? file, line: failure.line, column: failure.column, severity: severity,
                  message: failure.message.split(whereSeparator: \.isNewline).joined(separator: " "), fix: failure.fix)
    }

    public var isError: Bool { severity == "error" }

    public var dictionary: [String: Any] {
        var dict: [String: Any] = ["file": file, "severity": severity, "message": message]
        if let line { dict["line"] = line }
        if let column { dict["column"] = column }
        if fix != nil { dict["repairable"] = true }
        return dict
    }
}

public struct LoomCheckReport {
    public let files, checked, nodes: Int
    public let issues, repaired: [LoomCheckIssue]
    public let message, diff: String
    public let costs: [String: LoomScreenCost]
    public let costLimits: [String: [String: Double]]
    public let costLimitSources: [String: String]
    public let costRegressions: [String: [String]]
    public let payload: [String: Any]
    public let errors, skipped, warnings: Int
    public let ok: Bool
    public var json: Data { Data(LoomPortableCommandLine.jsonString(payload.merging(["ok": ok]) { _, new in new }).utf8) }

    init(_ data: Data) throws {
        struct Edit: Decodable { let offset: Int, old, new: String }
        struct Details: Decodable {
            let cost: [String: LoomScreenCost]?
            let costLimit: [String: [String: Double]]?
            let costLimitSource: [String: String]?
            let costRegressions: [String: [String]]?
        }
        struct Metadata: Decodable {
            let message: String, details: Details
            let errors, skipped, warnings: Int
            let fixes, repairs: [[Edit]?]
        }
        guard let split = data.firstIndex(of: 0),
              var raw = try JSONSerialization.jsonObject(with: data[(split + 1)...]) as? [String: Any],
              let ok = raw.removeValue(forKey: "ok") as? Bool,
              let files = raw["files"] as? Int, let checked = raw["checked"] as? Int, let nodes = raw["nodes"] as? Int
        else { throw LoomToolError("invalid check report") }
        let meta = try JSONDecoder().decode(Metadata.self, from: data[..<split])
        func read(_ name: String, _ fixes: [[Edit]?]) throws -> [LoomCheckIssue] {
            let rows = raw[name] as? [[String: Any]] ?? []
            guard rows.count == fixes.count else { throw LoomToolError("invalid check report") }
            return try zip(rows, fixes).map { row, edits in
                guard let file = row["file"] as? String, let severity = row["severity"] as? String, let message = row["message"] as? String else { throw LoomToolError("invalid check issue") }
                let fix = edits.map { LoomSourceFix($0.map { .init(offset: $0.offset, old: $0.old, new: $0.new) }) }
                return LoomCheckIssue(file: file, line: row["line"] as? Int, column: row["column"] as? Int, severity: severity, message: message, fix: fix)
            }
        }
        payload = raw
        (self.files, self.checked, self.nodes, self.ok) = (files, checked, nodes, ok)
        (errors, skipped, warnings) = (meta.errors, meta.skipped, meta.warnings)
        issues = try read("issues", meta.fixes)
        repaired = try read("repaired", meta.repairs)
        message = meta.message
        diff = raw["diff"] as? String ?? ""
        costs = meta.details.cost ?? [:]
        costLimits = meta.details.costLimit ?? [:]
        costLimitSources = meta.details.costLimitSource ?? [:]
        costRegressions = meta.details.costRegressions ?? [:]
    }
}

public enum LoomPortableCheck {
    public static func repositoryScreens(root: URL) -> [String: URL] {
        guard let data = try? LoomToolRequest.run("screens", ["root": root.path]),
              let paths = try? JSONDecoder().decode([String: String].self, from: data) else { return [:] }
        return paths.mapValues { URL(fileURLWithPath: $0) }
    }

    public static func resolveScreen(_ value: String, root: URL?, currentDirectory: URL) throws -> URL {
        let path = URL(fileURLWithPath: value, relativeTo: currentDirectory).standardizedFile
        if FileManager.default.fileExists(atPath: path.path) { return path }
        if let root, let file = repositoryScreens(root: root)[value] { return file }
        throw LoomToolError("screen or path not found: \(value)")
    }

    public static func checkFiles(_ path: URL?, root: URL?, currentDirectory: URL) throws -> [URL] {
        var request = ["directory": (path ?? currentDirectory).path]
        if path == nil { request["repository"] = root?.path }
        let data = try LoomToolRequest.run("checkFiles", request)
        return try JSONDecoder().decode([String].self, from: data).map { URL(fileURLWithPath: $0) }
    }

    public static func fixtureRegistry(for screen: URL, base: LoomLibraries) throws -> LoomLibraries {
        let manifest = screen.deletingPathExtension().appendingPathExtension("libraries.json")
        guard FileManager.default.fileExists(atPath: manifest.path) else { return base }
        let library = try LoomLibraryManifest.load(manifest)
        guard base.libraries[library.name] == nil else { return base }
        let local = LoomLibraries().merged(with: base)
        local.declare(library)
        return local
    }

    public static func loadStrings(_ url: URL) -> [String: String] {
        (NSDictionary(contentsOf: url) as? [String: String]) ?? [:]
    }

    public static func buildRegistry(profile: LoomHostProfile, libraries: [LoomLibrary]) -> LoomLibraries {
        let built = profile.libraries()
        for library in libraries where built.libraries[library.name] == nil {
            built.declare(library)
        }
        return built
    }

    public static func compileScreen(
        _ file: URL,
        source: String? = nil,
        prelude: LoomCompiler.PreparedPrelude,
        registry: LoomLibraries,
        trust: LoomTrust = .app,
        theme: LoomThemeVocabulary? = nil,
        performanceChecks: Bool = true,
        localizationReferences: (([(key: String, line: Int)]) -> Void)? = nil,
        warnings: ((CompileError) -> Void)? = nil
    ) throws -> Document {
        let text = try source ?? String(contentsOf: file, encoding: .utf8)
        let folder = file.deletingLastPathComponent()
        let resolvedFolder = folder.resolvedFile
        let document = try LoomCompiler.compile(
            text,
            prelude: prelude,
            libraries: registry,
            trust: trust,
            resources: LoomSVG.fileResolver(base: folder),
            modules: LoomModules.fileResolver(root: LoomScreenBuild.moduleRoot(from: resolvedFolder)),
            sourceID: resolvedFolder.appendingPathComponent(file.lastPathComponent).path,
            theme: theme,
            performanceChecks: performanceChecks,
            warnings: warnings,
            localizationReferences: localizationReferences
        )
        document.symbols?.assignRootFile(file.lastPathComponent, directories: [folder.path, resolvedFolder.path])
        return document
    }

    public static func check(
        path: URL?,
        root: URL?,
        currentDirectory: URL,
        profile: LoomHostProfile = .current,
        libraries: [LoomLibrary] = [],
        registry providedRegistry: LoomLibraries? = nil,
        trust: LoomTrust = .app,
        strings providedStrings: [String: String]? = nil,
        theme: LoomThemeVocabulary? = nil,
        fix: Bool = false,
        dryRun: Bool = false
    ) throws -> LoomCheckReport {
        let baseRegistry = providedRegistry ?? buildRegistry(profile: profile, libraries: libraries)
        let stringsFile = profile.tooling.stringsPath.flatMap { root?.appendingPathComponent($0) }
        var request = try LoomToolRequest.environment(baseRegistry, prelude: profile.prelude)
        request["directory"] = (path ?? currentDirectory).path
        if path == nil { request["repository"] = root?.path }
        request["strings"] = providedStrings ?? stringsFile.map(loadStrings) ?? [:]
        request["colors"] = theme.map { Array($0.colors) }
        request["fonts"] = theme.map { Array($0.fonts) }
        request["trust"] = trust.name
        request["fix"] = fix
        request["dryRun"] = dryRun
        return try LoomCheckReport(LoomToolRequest.run("check", request))
    }
}
