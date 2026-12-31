import Foundation
import LoomCore

public struct LoomHostProfileFile: Encodable {
    public static let fileName = "profile.json"

    public var name: String
    public var prelude: String?
    public var preludeDocs: String?
    public var docs: [String: String]?
    public var libraries: [String]
    public var icons: String?
    public var contracts: String?
    public var referencePrelude: String?

    private struct Contents: Decodable {
        let name: String
        let prelude, preludeDocs, referencePrelude: String?
        let docs: [String: String]
        let libraries: [LoomLibraryManifest]
        let icons: Data?
        let contracts: [String: LoomComponentContract]
    }

    public static func load(_ directory: URL) throws -> LoomHostProfile {
        let data = try LoomToolRequest.run("hostProfile", ["path": directory.standardizedFile.path])
        let file = try JSONDecoder().decode(Contents.self, from: data)
        let declared = try file.libraries.map { try $0.library() }
        var profile = LoomHostProfile(name: file.name, prelude: { file.prelude }, preludeDocs: { file.preludeDocs }, docs: file.docs.mapValues { text in { text } }, libraries: {
            LoomLibraries.standard.merged(with: LoomLibraries(declared))
        }, iconTable: file.icons)
        profile.previewContracts = file.contracts
        profile.contractNames = Set(file.contracts.keys)
        profile.referencePrelude = file.referencePrelude.map { text in { text } }
        return profile
    }

    static func isTopicName(_ topic: String) -> Bool {
        !topic.isEmpty && topic.count <= 64 && topic.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") }
    }

    public static func write(_ profile: LoomHostProfile, to directory: URL) throws {
        let fm = FileManager.default
        let librariesDirectory = directory.appendingPathComponent("libraries", isDirectory: true)
        try fm.createDirectory(at: librariesDirectory, withIntermediateDirectories: true)
        let options: Data.WritingOptions = directory.allowsAtomicWrites ? .atomic : []
        let standard = Set(LoomLibraries.standard.libraries.keys)
        let libraries = profile.libraries().libraries.values.filter { !standard.contains($0.name) }.sorted { $0.name < $1.name }
        var paths: [String] = []
        for library in libraries {
            let path = "libraries/\(library.name).json"
            try LoomLibraryManifest.data(library).write(to: directory.appendingPathComponent(path), options: options)
            paths.append(path)
        }
        var file = LoomHostProfileFile(name: profile.name, prelude: nil, preludeDocs: nil, docs: nil, libraries: paths)
        if let icons = profile.iconTable {
            try icons.write(to: directory.appendingPathComponent("icons.lvt"), options: options)
            file.icons = "icons.lvt"
        }
        if let prelude = profile.prelude {
            try Data(prelude.utf8).write(to: directory.appendingPathComponent("prelude.loom"), options: options)
            file.prelude = "prelude.loom"
        }
        if let docs = profile.preludeDocs {
            try Data(docs.utf8).write(to: directory.appendingPathComponent("prelude.md"), options: options)
            file.preludeDocs = "prelude.md"
        }
        var topics: [String: String] = [:]
        for topic in profile.docTopics where isTopicName(topic) {
            guard let text = profile.doc(topic) else { continue }
            let path = "docs/\(topic).md"
            try fm.createDirectory(at: directory.appendingPathComponent("docs", isDirectory: true), withIntermediateDirectories: true)
            try Data(text.utf8).write(to: directory.appendingPathComponent(path), options: options)
            topics[topic] = path
        }
        file.docs = topics.isEmpty ? nil : topics
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        if !profile.previewContracts.isEmpty {
            let data = try encoder.encode(profile.previewContracts)
            try data.write(to: directory.appendingPathComponent("contracts.json"), options: options)
            file.contracts = "contracts.json"
        }
        if let reference = profile.referencePrelude?() {
            try Data(reference.utf8).write(to: directory.appendingPathComponent("reference.loom"), options: options)
            file.referencePrelude = "reference.loom"
        }
        try encoder.encode(file).write(to: directory.appendingPathComponent(fileName), options: options)
    }
}
