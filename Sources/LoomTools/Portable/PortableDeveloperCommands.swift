import Foundation
import LoomCompiler
@_spi(LoomTools) import LoomCore
@_spi(LoomTools) import LoomUI

public enum LoomPortableDiff {
    public static func readTree(_ url: URL) throws -> [[String: Any]] {
        let data = try Data(contentsOf: url)
        guard let value = LoomJSON.decodeUTF8(data, maxBytes: 4 << 20, maxNodes: 200000, maxDepth: 32)?.json,
              let rows = value as? [[String: Any]] ?? (value as? [String: Any])?["elements"] as? [[String: Any]] else {
            throw LoomToolError("Expected an element tree")
        }
        return rows
    }

    public static func compare(before: URL, after: URL, points: Double = 0, color: Int = 0) throws -> [[String: Any]] {
        guard points.isFinite, points >= 0 else {
            throw LoomToolError("--points takes a finite nonnegative number")
        }
        guard color >= 0 else {
            throw LoomToolError("--color takes a nonnegative integer")
        }
        return LoomElementDiff.compare(try readTree(before), try readTree(after), points: points, color: color)
    }
}

public enum LoomPortableFind {
    public struct ScreenMatch: Equatable, Decodable {
        public let id: String
        public let file: String
        public var hosts: [String] = []
        public var libraries: [String] = []
        public let imports: [String]

        public var formattedLines: [String] {
            ["  \(file)"] + (hosts + libraries).map { "    \($0)" }
        }

        public var dictionary: [String: Any] {
            ["id": id, "file": file, "hosts": hosts, "libraries": libraries, "imports": imports]
        }
    }

    public struct Match: Equatable, Decodable {
        public let key: String
        public let text: String
        public let screens: [ScreenMatch]

        public var formattedText: String {
            (["\(key) — \(text)"] + screens.flatMap(\.formattedLines)).joined(separator: "\n")
        }

        public var dictionary: [String: Any] {
            ["key": key, "text": text, "screens": screens.map(\.dictionary)]
        }
    }

    public static func matchingStrings(_ query: String, in table: [String: String], limit: Int = 15) -> [(key: String, value: String)] {
        guard let data = try? LoomToolRequest.run("matches", ["query": query, "strings": table, "limit": limit]),
              let pairs = try? JSONDecoder().decode([[String]].self, from: data) else { return [] }
        return pairs.compactMap { $0.count == 2 ? ($0[0], $0[1]) : nil }
    }

    public static func find(_ query: String, at root: URL, strings: [String: String], hostSources: [String]) throws -> [Match] {
        struct Report: Decodable { let matches: [Match] }
        let data = try LoomToolRequest.run("find", ["directory": root.path, "query": query, "strings": strings, "sources": hostSources])
        return try JSONDecoder().decode(Report.self, from: data).matches
    }
}

public enum LoomPortableAST {
    public static let maxDiffLines = 80
    public static let maxEdits = 64

    public static func shortDiff(from old: String, to new: String, name: String) -> String {
        guard old != new else { return "" }
        guard let diff = LoomTextMerge.unifiedDiff(from: old, to: new, name: name + ".loom") else {
            return "the change is too large to diff"
        }
        let lines = LoomTextMerge.lines(diff)
        guard lines.count > maxDiffLines else { return diff }
        return lines.prefix(maxDiffLines).joined(separator: "\n") + "\n… \(lines.count - maxDiffLines) more diff lines"
    }

    public static func apply(_ edits: [[String: Any]], to base: String) throws -> String {
        guard edits.count <= maxEdits else {
            throw LoomToolError("at most \(maxEdits) edits at a time; send the whole source with loom_write_screen instead")
        }
        var text = base
        for (index, edit) in edits.enumerated() {
            let number = index + 1
            if let operation = edit["op"] as? String {
                guard operation != "restore", let fields = edit as? [String: String] else {
                    throw LoomToolError("Invalid structural edit")
                }
                text = try (LoomCompilation.editSource ?? LoomElementSource.edit)(text, fields)
                continue
            }
            guard let old = edit["old"] as? String, !old.isEmpty else {
                throw LoomToolError("edit \(number) has no old text")
            }
            let new = (edit["new"] as? String) ?? ""
            guard let first = text.range(of: old) else {
                throw LoomToolError("edit \(number): old text is not in the screen; copy it exactly from loom_read_screen, including spaces")
            }
            if text.range(of: old, range: text.index(after: first.lowerBound)..<text.endIndex) != nil {
                throw LoomToolError("edit \(number): old text occurs more than once; include more of the surrounding lines")
            }
            if old.first?.isUppercase == true, new.first?.isUppercase == true {
                let structural = ["op": "replace", "offset": String(first.lowerBound.utf16Offset(in: text)), "old": String(text[first]), "value": new]
                if let replacement = try? (LoomCompilation.editSource ?? LoomElementSource.edit)(text, structural) {
                    text = replacement
                    continue
                }
            }
            text.replaceSubrange(first, with: new)
        }
        guard text != base else { throw LoomToolError("the edits change nothing") }
        return text
    }

    public static func edit(
        file: URL,
        edits: [[String: String]],
        output: URL? = nil,
        profile: LoomHostProfile = .current,
        libraries: [LoomLibrary] = [],
        registry providedRegistry: LoomLibraries? = nil,
        trust: LoomTrust = .app,
        theme: LoomThemeVocabulary? = nil,
        compile providedCompile: ((URL, String) throws -> Document)? = nil
    ) throws -> (diff: String, source: String) {
        let base = try String(contentsOf: file, encoding: .utf8)
        guard !edits.isEmpty, edits.allSatisfy({ $0["op"] != nil }) else {
            throw LoomToolError("Expected structural operations")
        }
        let source = try apply(edits, to: base)
        if let providedCompile {
            _ = try providedCompile(file, source)
        } else {
            let baseRegistry = providedRegistry ?? LoomPortableCheck.buildRegistry(profile: profile, libraries: libraries)
            let registry = try LoomPortableCheck.fixtureRegistry(for: file, base: baseRegistry)
            let prelude = try LoomCompiler.PreparedPrelude(profile.prelude ?? "")
            _ = try LoomPortableCheck.compileScreen(file, source: source, prelude: prelude, registry: registry, trust: trust, theme: theme)
        }
        let diff = shortDiff(from: base, to: source, name: file.deletingPathExtension().lastPathComponent)
        if let output {
            let target = output.standardizedFile
            let original = file.standardizedFile
            guard target.pathExtension == "loom", !FileManager.default.fileExists(atPath: target.path) || target == original else {
                throw LoomToolError("Choose a new .loom file or the original screen")
            }
            guard try String(contentsOf: file, encoding: .utf8) == base else {
                throw LoomToolError("The screen changed")
            }
            try source.write(to: target, atomically: target.deletingLastPathComponent().allowsAtomicWrites, encoding: .utf8)
        }
        return (diff: diff, source: source)
    }
}
