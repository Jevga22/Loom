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

    public var formattedLine: String {
        let location = line.map { ":\($0)" + (column.map { $0 > 0 ? ":\($0)" : "" } ?? "") } ?? ""
        return "\(file)\(location) \(message)"
    }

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
    public let json: Data
    public var errors: Int { issues.filter(\.isError).count }
    public var skipped: Int { issues.filter { $0.severity == "skipped" }.count }
    public var warnings: Int { issues.count - errors - skipped }
    public var ok: Bool { errors == 0 }

    init(_ data: Data) throws {
        struct Edit: Decodable { let offset: Int, old, new: String }
        struct Issue: Decodable {
            let file, severity, message: String
            let line, column: Int?

            func issue(_ edits: [Edit]?) -> LoomCheckIssue {
                let fix = edits.map { LoomSourceFix($0.map { .init(offset: $0.offset, old: $0.old, new: $0.new) }) }
                return LoomCheckIssue(file: file, line: line, column: column, severity: severity, message: message, fix: fix)
            }
        }
        struct Report: Decodable {
            let files, checked, nodes: Int
            let issues: [Issue]
            let repaired: [Issue]?
            let diff: String?
        }
        struct Details: Decodable {
            let cost: [String: LoomScreenCost]?
            let costLimit: [String: [String: Double]]?
            let costLimitSource: [String: String]?
            let costRegressions: [String: [String]]?
        }
        struct Reply: Decodable {
            let message: String, report: Report, details: Details
            let fixes, repairs: [[Edit]?]
        }
        let reply = try JSONDecoder().decode(Reply.self, from: data)
        let report = reply.report
        guard report.issues.count == reply.fixes.count, (report.repaired ?? []).count == reply.repairs.count,
              let object = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              var raw = object["report"] as? [String: Any] else { throw LoomToolError("invalid check report") }
        json = try JSONSerialization.data(withJSONObject: raw, options: [.sortedKeys])
        raw.removeValue(forKey: "ok")
        payload = raw
        (files, checked, nodes) = (report.files, report.checked, report.nodes)
        issues = zip(report.issues, reply.fixes).map { $0.issue($1) }
        repaired = zip(report.repaired ?? [], reply.repairs).map { $0.issue($1) }
        message = reply.message
        diff = report.diff ?? ""
        costs = reply.details.cost ?? [:]
        costLimits = reply.details.costLimit ?? [:]
        costLimitSources = reply.details.costLimitSource ?? [:]
        costRegressions = reply.details.costRegressions ?? [:]
    }
}

public enum LoomPortableCheck {
    public static func repositoryScreens(root: URL) -> [String: URL] {
        var out: [String: URL] = [:]
        let packages = root.appendingPathComponent("packages")
        for package in (try? FileManager.default.contentsOfDirectory(at: packages, includingPropertiesForKeys: nil)) ?? [] {
            let sources = package.appendingPathComponent("Sources")
            for target in (try? FileManager.default.contentsOfDirectory(at: sources, includingPropertiesForKeys: nil)) ?? [] {
                let dir = target.appendingPathComponent("Loom")
                for file in (try? FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil)) ?? []
                    where file.pathExtension == "loom" && !file.lastPathComponent.hasSuffix(".test.loom") && !file.lastPathComponent.hasSuffix(".mock.loom") {
                    if !FileManager.default.fileExists(atPath: file.deletingPathExtension().appendingPathExtension("loomb").path),
                       let source = try? String(contentsOf: file, encoding: .utf8), LoomCompiler.isModuleSource(source) { continue }
                    out[file.deletingPathExtension().lastPathComponent] = file
                }
            }
        }
        return out
    }

    static func followingLink(_ folder: URL) -> URL {
        (try? FileManager.default.destinationOfSymbolicLink(atPath: folder.path)) == nil ? folder : folder.resolvedFile
    }

    public static func walk(_ folder: URL, matching: (URL) -> Bool) -> [URL] {
        let skipped = ["submodules", "third-party", "node_modules"]
        var urls: [URL] = []
        #if os(Windows)
        var folders = [folder]
        while let next = folders.popLast() {
            for name in (try? FileManager.default.contentsOfDirectory(atPath: next.path)) ?? [] where !name.hasPrefix(".") {
                let url = next.appendingPathComponent(name, isDirectory: false)
                let values = try? url.resourceValues(forKeys: [.isDirectoryKey, .isHiddenKey])
                if values?.isHidden == true { continue }
                if matching(url) { urls.append(url) }
                if values?.isDirectory == true, !skipped.contains(name), (try? FileManager.default.destinationOfSymbolicLink(atPath: url.path)) == nil { folders.append(url) }
            }
        }
        #else
        let walker = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: [], options: [.skipsHiddenFiles, .skipsPackageDescendants])
        while let url = walker?.nextObject() as? URL {
            if skipped.contains(url.lastPathComponent) { walker?.skipDescendants() }
            if matching(url) { urls.append(url) }
        }
        #endif
        return urls.sorted { $0.path < $1.path }
    }

    public static func resolveScreen(_ value: String, root: URL?, currentDirectory: URL) throws -> URL {
        let path = URL(fileURLWithPath: value, relativeTo: currentDirectory).standardizedFile
        if FileManager.default.fileExists(atPath: path.path) { return path }
        if let root, let file = repositoryScreens(root: root)[value] { return file }
        throw LoomToolError("screen or path not found: \(value)")
    }

    public static func checkFiles(_ path: URL?, root: URL?, currentDirectory: URL) throws -> [URL] {
        func withSidecars(_ screen: URL) -> [URL] {
            let stem = screen.deletingPathExtension()
            let companions = ["test.loom", "mock.loom", "mock.json"].map(stem.appendingPathExtension)
            return [screen] + companions.filter { FileManager.default.fileExists(atPath: $0.path) }
        }
        var directory: ObjCBool = false
        if let path, FileManager.default.fileExists(atPath: path.path, isDirectory: &directory), !directory.boolValue {
            return path.pathExtension == "loom" && !path.deletingPathExtension().lastPathComponent.hasSuffix(".test") &&
                !path.deletingPathExtension().lastPathComponent.hasSuffix(".mock") ? withSidecars(path) : [path]
        }
        if path == nil, let root {
            let screens = repositoryScreens(root: root)
            guard !screens.isEmpty else { throw LoomToolError("no Loom screens in \(root.path)") }
            return screens.values.flatMap(withSidecars).sorted { $0.path < $1.path }
        }
        let folder = path ?? currentDirectory
        let files = walk(followingLink(folder)) { $0.pathExtension == "loom" || $0.lastPathComponent.hasSuffix(".mock.json") }
        guard !files.isEmpty else { throw LoomToolError("no Loom sources in \(folder.path)") }
        return files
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

    static func screenGroups(_ files: [URL]) -> [ArraySlice<URL>] {
        var groups: [ArraySlice<URL>] = []
        var start = files.startIndex
        for index in files.indices.dropFirst() where !isSidecar(files[index]) {
            groups.append(files[start..<index])
            start = index
        }
        if start < files.endIndex { groups.append(files[start...]) }
        return groups
    }

    private static func isSidecar(_ file: URL) -> Bool {
        [".test.loom", ".mock.loom", ".mock.json"].contains { file.lastPathComponent.hasSuffix($0) }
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
        let files = try checkFiles(path, root: root, currentDirectory: currentDirectory)
        let baseRegistry = providedRegistry ?? buildRegistry(profile: profile, libraries: libraries)
        let strings = providedStrings ?? (root.flatMap { root in
            profile.tooling.stringsPath.map { loadStrings(root.appendingPathComponent($0)) }
        } ?? [:])
        var request = try LoomToolRequest.environment(baseRegistry, prelude: profile.prelude)
        request["paths"] = files.map(\.path)
        request["directory"] = (path.map { files.first == $0 ? $0.deletingLastPathComponent() : $0 } ?? root ?? currentDirectory).path
        request["strings"] = strings
        request["trust"] = trust.name
        request["fix"] = fix
        request["dryRun"] = dryRun
        return try LoomCheckReport(LoomToolRequest.run("check", request))
    }
}
