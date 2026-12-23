import Foundation

struct LoomLiveRules {
    let themePath: String?
    let preludePath: String?
    let librariesPath: String?
    let preludeFamiliesDirectory: String?

    func isWatched(_ path: String) -> Bool {
        if path == librariesPath || path == themePath || path == preludePath { return true }
        if Self.isStrings(path) || Self.isMock(path) { return !Self.containsBuildDirectory(path) }
        return Self.isScreenSource(path) && !Self.containsBuildDirectory(path)
    }

    func isPreludeFamily(_ path: String) -> Bool {
        guard let preludeFamiliesDirectory else { return false }
        return path.hasPrefix(preludeFamiliesDirectory) && Self.hasSuffix(path, ".loom")
    }

    static func isStrings(_ path: String) -> Bool {
        hasSuffix(path, "/Localizable.strings")
    }

    static func isMock(_ path: String) -> Bool {
        hasSuffix(path, ".mock.json") || hasSuffix(path, ".mock.loom")
    }

    static func isScreenSource(_ path: String) -> Bool {
        hasSuffix(path, ".loom") && !hasSuffix(path, ".test.loom") && !hasSuffix(path, ".mock.loom")
    }

    static func hasSuffix(_ path: String, _ suffix: String) -> Bool {
        let wanted = suffix.utf8
        let tail = path.utf8.suffix(wanted.count)
        return tail.count == wanted.count && tail.elementsEqual(wanted)
    }

    private static let buildDirectory = Array("/.build/".utf8)

    static func containsBuildDirectory(_ path: String) -> Bool {
        let bytes = Array(path.utf8)
        let pattern = buildDirectory
        guard bytes.count >= pattern.count else { return false }
        var start = 0
        while start + pattern.count <= bytes.count {
            if bytes[start] == pattern[0], bytes[start..<(start + pattern.count)].elementsEqual(pattern) { return true }
            start += 1
        }
        return false
    }
}

struct LoomLiveChange {
    let rescan: Bool
    let sources: Set<String>
    let reloadsPrelude: Bool
    let reloadsLibraries: Bool
    let reloadsAppearance: Bool
    let reloadsMocks: Bool

    init(_ changes: Set<String>, rescan: Bool, rules: LoomLiveRules) {
        self.rescan = rescan
        sources = changes.filter { LoomLiveRules.isScreenSource($0) && !rules.isPreludeFamily($0) }
        reloadsPrelude = rescan || rules.preludePath.map { changes.contains($0) } == true || changes.contains(where: rules.isPreludeFamily)
        reloadsLibraries = rescan || rules.librariesPath.map { changes.contains($0) } == true
        reloadsAppearance = rescan || changes.contains { LoomLiveRules.isStrings($0) || $0 == rules.themePath }
        reloadsMocks = rescan || changes.contains(where: LoomLiveRules.isMock)
    }

    func needsIndex(_ indexedPaths: Set<String>) -> Bool {
        rescan || sources.contains { !indexedPaths.contains($0) }
    }

    func sourceIDs(location: (String) -> URL?) -> [String] {
        sources.map { URL(fileURLWithPath: $0).deletingPathExtension().lastPathComponent }
            .filter { id in
                guard let file = location(id) else { return false }
                return sources.contains(file.path)
            }
    }

    func touchesImports(of source: URL) -> Bool {
        let directory = source.deletingLastPathComponent().path + "/"
        return sources.contains { $0.hasPrefix(directory) }
    }

    func recompiles(known: Set<String>, sourceIDs: [String], dependents: Set<String>, librariesChanged: Bool) -> (ids: Set<String>, retryingFailures: Set<String>) {
        (reloadsPrelude || librariesChanged ? known.union(sourceIDs) : Set(sourceIDs).union(dependents), rescan ? known : dependents)
    }
}
