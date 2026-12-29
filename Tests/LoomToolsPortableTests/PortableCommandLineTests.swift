import Foundation
import LoomCompiler
import LoomCore
@testable import LoomTools
import XCTest

final class PortableCommandLineTests: XCTestCase {
    private func sampleProfile() -> LoomHostProfile {
        let library = LoomLibrary(name: "shop", summary: "Sample shop helpers.", functions: [
            LoomFunction("price", ["item", "currency"], parameterTypes: ["string", "string?"], optional: 1, returnType: "string", example: "shop.price(\"tea\")", summary: "Formats a price."),
            LoomFunction("buy", ["item"], kind: .action, access: .user, permission: "shop.buy", summary: "Buys an item."),
            LoomFunction("stock", kind: .source, access: .app, summary: "Current stock."),
            LoomFunction("search", ["query"], kind: .async, summary: "Searches catalog."),
        ])
        return LoomHostProfile(
            name: "Shop",
            prelude: { "component PriceBadge(item) { Text(shop.price(item)) }\n" },
            preludeDocs: { "# Shop prelude\n\nUse `PriceBadge(item)` for prices.\n" },
            docs: ["shopguide": { "# Shop guide\n\n## Checkout\n\nAlways show the currency.\n" }],
            libraries: { LoomLibraries.standard.merged(with: LoomLibraries([library])) }
        )
    }

    private let button = #"component Action(h = 32) { Text("Open").frame(height: h).id("press").accessibility(role: "button").onTap { emit("open") } }"#
    private let catalog = #"""
    {
      "Action": {"family":"test","version":1,"summary":"","parameters":["h = 32"],"sample":"","variants":["h: 48"],
                 "ids":["press"],"roles":["button"],"events":{"open":[0]},"sizes":{"press":{"height":"h"}}},
      "Missing": {"family":"test","version":1,"summary":"","parameters":[],"sample":""}
    }
    """#

    private func contracts(_ args: [String], in folder: URL, exit: Int32, line: UInt = #line) throws -> [String: Any] {
        let result = LoomPortableCommandLine.run(["loomc", "contract-test", "--json"] + args, currentDirectory: folder)
        XCTAssertEqual(result.exitCode, exit, result.stdout + result.stderr, line: line)
        XCTAssertTrue(result.stderr.isEmpty, result.stderr, line: line)
        let report = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(result.stdout.utf8)) as? [String: Any])
        XCTAssertEqual(report["ok"] as? Bool, exit == 0, line: line)
        return report
    }

    func testExportedProfileKeepsContractAndReferenceWhenOverridingPrelude() throws {
        let folder = try temporaryFolder()
        let silent = #"component Action(h = 32) { Text("Open").frame(height: h).id("press").accessibility(role: "button") }"#
        var host = LoomHostProfile(name: "Sample", prelude: { silent }, libraries: { .standard })
        host.referencePrelude = { silent }
        host.previewContracts = try JSONDecoder().decode([String: LoomComponentContract].self, from: Data(catalog.utf8))
        host.previewContracts["Action"]?.name = "Action"
        host.previewContracts["Missing"] = nil
        try button.write(to: folder.appendingPathComponent("active.loom"), atomically: true, encoding: .utf8)
        let export = LoomPortableCommandLine.run(["loomc", "export-profile", "host", "--prelude", "active.loom"], host: host, currentDirectory: folder)
        XCTAssertEqual(export.exitCode, 0, export.stderr)
        let loaded = try LoomHostProfileFile.load(folder.appendingPathComponent("host"))
        XCTAssertEqual(loaded.previewContracts, host.previewContracts)
        XCTAssertEqual(loaded.contractNames, ["Action"])
        XCTAssertEqual(loaded.referencePrelude?(), silent)
        let args = ["--profile", "host"]
        let active = try contracts(args, in: folder, exit: 0)
        XCTAssertEqual(active["events"] as? Int, 1)
        try silent.write(to: folder.appendingPathComponent("silent.loom"), atomically: true, encoding: .utf8)
        let override = args + ["--prelude", "silent.loom"]
        let compared = try contracts(override, in: folder, exit: 0)
        XCTAssertEqual((compared["conditional"] as? [String: [String]])?["Action"], ["event missing open"])
        _ = try contracts(override + ["--reference", "active.loom"], in: folder, exit: 1)
    }

    func testNewScaffoldCreatesCompilableScreenAndRejectsBadUsage() throws {
        let folder = try temporaryFolder()
        let badUsage = LoomPortableCommandLine.run(["loomc", "new"], currentDirectory: folder)
        XCTAssertEqual(badUsage.exitCode, 2)
        XCTAssertTrue(badUsage.stderr.contains("Usage:"))

        let created = LoomPortableCommandLine.run(["loomc", "new", "screen", "screens/demo.card"], currentDirectory: folder)
        XCTAssertEqual(created.exitCode, 0, created.stderr)
        XCTAssertTrue(created.stdout.contains("Created"))
        let loomFile = folder.appendingPathComponent("screens/demo.card.loom")
        XCTAssertTrue(FileManager.default.fileExists(atPath: loomFile.path))

        let duplicate = LoomPortableCommandLine.run(["loomc", "new", "screen", "screens/demo.card"], currentDirectory: folder)
        XCTAssertEqual(duplicate.exitCode, 1)
        XCTAssertTrue(duplicate.stderr.contains("already exists"))
    }

    func testCommandsOfTheMacToolSayThatTheyAreNotHere() throws {
        let folder = try temporaryFolder()
        let options = ["test": "--test", "shot": "--shot", "tree": "--inspect, or --shot with --tree", "query": "--query",
                       "validate": "--validate", "run": "--journal", "profile": "--profile", "budget": "--budget",
                       "record": "--record", "previews": "--previews", "task": "", "bench": ""]
        for (name, option) in options {
            let result = LoomPortableCommandLine.run(["loomc", name, "screen.loom"], currentDirectory: folder)
            let desktop = option.isEmpty ? "" : ". On Linux and Windows use LoomDesktop \(option) from Devkit/desktop"
            XCTAssertEqual(result.exitCode, 2, name)
            XCTAssertEqual(result.stderr, "loomc \(name) is only in the macOS loomc\(desktop)\n")
        }
    }

    func testCommandsOfTheMacToolAnswerWithOneJSONObject() throws {
        let folder = try temporaryFolder()
        let payload = try json(["test", "screen.loom", "--json"], exitCode: 2, in: folder)
        XCTAssertEqual(payload["ok"] as? Bool, false)
        XCTAssertEqual((payload["error"] as? String)?.hasPrefix("loomc test is only in the macOS loomc"), true)
    }

    func testOnlyAFileWithTheNameOfACommandIsCompiled() throws {
        let folder = try temporaryFolder()
        try FileManager.default.createDirectory(at: folder.appendingPathComponent("test"), withIntermediateDirectories: false)
        let directory = LoomPortableCommandLine.run(["loomc", "test"], currentDirectory: folder)
        XCTAssertEqual(directory.exitCode, 2)
        XCTAssertTrue(directory.stderr.hasPrefix("loomc test is only in the macOS loomc"), directory.stderr)
        try Data(#"Text("a")"#.utf8).write(to: folder.appendingPathComponent("run"))
        let file = LoomPortableCommandLine.run(["loomc", "run"], currentDirectory: folder)
        XCTAssertEqual(file.exitCode, 0, file.stderr)
    }

    private func json(_ arguments: [String], exitCode: Int32, in folder: URL) throws -> [String: Any] {
        let result = LoomPortableCommandLine.run(["loomc"] + arguments, currentDirectory: folder)
        XCTAssertEqual(result.exitCode, exitCode, result.stdout + result.stderr)
        XCTAssertEqual(result.stderr, "")
        return try XCTUnwrap(JSONSerialization.jsonObject(with: Data(result.stdout.utf8)) as? [String: Any], result.stdout)
    }

    func testExportProfileAndCompileWithProfilePreludeAndLibraryManifest() throws {
        let folder = try temporaryFolder()
        let profile = sampleProfile()
        let exported = LoomPortableCommandLine.run(["loomc", "export-profile", "host-profile"], host: profile, currentDirectory: folder)
        XCTAssertEqual(exported.exitCode, 0, exported.stderr)
        XCTAssertEqual(exported.stdout, "host-profile: Shop profile\n")

        let profileDir = folder.appendingPathComponent("host-profile")
        let loaded = try LoomHostProfileFile.load(profileDir)
        XCTAssertEqual(loaded.name, "Shop")
        XCTAssertEqual(loaded.prelude, profile.prelude)
        XCTAssertEqual(loaded.preludeDocs, profile.preludeDocs)
        XCTAssertEqual(loaded.doc("shopguide"), profile.doc("shopguide"))
        XCTAssertEqual(loaded.libraries().libraries["shop"], profile.libraries().libraries["shop"])

        let screen = folder.appendingPathComponent("cart.loom")
        try Data("import shop\nVStack { PriceBadge(item: \"tea\")\nButton(\"Buy\") { shop.buy(\"tea\") } }\n".utf8).write(to: screen)

        let withProfile = LoomPortableCommandLine.run(["loomc", "cart.loom", "--profile", "host-profile", "-o", "cart.loomb"], currentDirectory: folder)
        XCTAssertEqual(withProfile.exitCode, 0, withProfile.stderr)
        XCTAssertTrue(FileManager.default.fileExists(atPath: folder.appendingPathComponent("cart.loomb").path))

        let withExplicitFlags = LoomPortableCommandLine.run(
            ["loomc", "cart.loom", "--prelude", "host-profile/prelude.loom", "--library", "host-profile/libraries/shop.json"],
            currentDirectory: folder
        )
        XCTAssertEqual(withExplicitFlags.exitCode, 0, withExplicitFlags.stderr)
    }

    func testProfileValidationRejectsEscapesInvalidUTF8AndDuplicateKeys() throws {
        let folder = try temporaryFolder()
        let profileFile = folder.appendingPathComponent(LoomHostProfileFile.fileName)

        for escaped in ["../outside.json", "/etc/passwd", "\\outside.json", "C:\\outside.json"] {
            let escapedJSON = escaped.replacingOccurrences(of: "\\", with: "\\\\")
            try Data("{\"name\":\"Escape\",\"libraries\":[\"\(escapedJSON)\"]}".utf8).write(to: profileFile)
            XCTAssertThrowsError(try LoomHostProfileFile.load(folder), escaped)
        }

        var invalidUTF8 = Data(#"{"name":"Shop","libraries":[]}"#.utf8)
        invalidUTF8[10] = 0xff
        try invalidUTF8.write(to: profileFile)
        XCTAssertThrowsError(try LoomHostProfileFile.load(folder))

        try Data(#"{"name":"A","name":"B","libraries":[]}"#.utf8).write(to: profileFile)
        XCTAssertThrowsError(try LoomHostProfileFile.load(folder))
    }

    func testLibraryManifestsReadLikeTheJSONDecoder() throws {
        let file = try temporaryFolder().appendingPathComponent("shop.json")
        let whole = #"{"name":"shop","summary":"S","binding":null,"extra":[1],"functions":[{"name":"shop.buy","parameters":["item","count"],"parameterDetails":[{"name":"item","type":"string","nullable":false},{"name":"count","type":"int","nullable":true}],"optional":1,"kind":"action","access":"app","summary":"Buys","permission":"shop.buy","returnType":null,"examples":["shop.buy(1)","x"],"sensitive":"money"}]}"#
        let edits: [(String, String)] = [
            ("", ""), (#""binding":null,"#, ""), (#""binding":null"#, #""binding":"Shop""#), (#""binding":null"#, #""binding":1"#),
            (#""optional":1"#, #""optional":1.0"#), (#""optional":1"#, #""optional":1.5"#), (#""optional":1"#, #""optional":true"#),
            (#""optional":1"#, #""optional":99999999999999999999"#), (#""optional":1"#, #""optional":01"#), (#""optional":1"#, #""optional":null"#),
            (#""optional":1,"#, ""), (#""nullable":true"#, #""nullable":1"#), (#""nullable":true"#, #""nullable":null"#), (#","nullable":true"#, ""),
            (#""summary":"S""#, #""summary":null"#), (#""summary":"S""#, #""summary":"\ud800""#), (#""summary":"S""#, #""summary":"😀""#),
            (#""summary":"S""#, "\"summary\":\"\u{1}\""), (#""parameters":["item","count"]"#, #""parameters":["item",2]"#),
            (#""parameters":["item","count"]"#, #""parameters":{}"#), (#""examples":["shop.buy(1)","x"]"#, #""examples":[null]"#),
            (#""examples":["shop.buy(1)","x"]"#, #""examples":[]"#), (#""functions":["#, #""functions":[null,"#), (#""functions":["#, ##""functions":[[],"##),
            (#""extra":[1]"#, #""extra":[1,]"#), (#""extra":[1]"#, #""name":"twice""#), (#""sensitive":"money""#, #""sensitive":7"#), ("}]}", "}]"),
        ]
        for (old, new) in edits {
            let text = old.isEmpty ? whole : whole.replacingOccurrences(of: old, with: new)
            XCTAssertTrue(old.isEmpty || text != whole, old)
            let data = Data(text.utf8)
            try data.write(to: file)
            let read = Result { try LoomPortableJSON.decode(LoomLibraryManifest.self, file: file, LoomLibraryManifest.init) }
            let expected = Result { try LoomPortableJSON.decode(LoomLibraryManifest.self, file: file) }
            switch (read, expected) {
            case let (.success(read), .success(expected)):
                let encoder = JSONEncoder()
                encoder.outputFormatting = .sortedKeys
                XCTAssertEqual(try encoder.encode(read), try encoder.encode(expected), new)
            case let (.failure(read), .failure(expected)): XCTAssertEqual("\(read)", "\(expected)", new)
            default: XCTFail("\(new): \(read) instead of \(expected)")
            }
        }
        try Data(whole.utf8).write(to: file)
        let buy = try XCTUnwrap(LoomLibraryManifest.load(file).functions.first)
        XCTAssertEqual(buy.sensitive, .money)
        XCTAssertEqual(buy.parameterTypes, ["string", "int?"])
        for sensitive in LoomSensitivity.allCases {
            try Data(whole.replacingOccurrences(of: "\"money\"", with: "\"\(sensitive)\"").utf8).write(to: file)
            XCTAssertEqual(try LoomLibraryManifest.load(file).functions.first?.sensitive, sensitive)
        }
        try Data(whole.replacingOccurrences(of: "\"money\"", with: "\"cash\"").utf8).write(to: file)
        XCTAssertThrowsError(try LoomLibraryManifest.load(file)) { XCTAssertEqual("\($0)", "invalid function sensitivity cash") }
    }

    func testTheListOfDocsDoesNotBuildTheLibraries() throws {
        let repo = try temporaryFolder()
        var registryBuilds = 0
        let lazyHost = LoomHostProfile(name: "Lazy", prelude: { nil }, libraries: {
            registryBuilds += 1
            return .standard
        })
        XCTAssertEqual(LoomPortableCommandLine.run(["loomc", "docs", "--repo", repo.path], host: lazyHost, currentDirectory: repo).exitCode, 0)
        XCTAssertEqual(registryBuilds, 0)
    }

    func testParseSubcommandHandlesFlagsRepeatableAndValidation() throws {
        let parsed = try LoomPortableCommandLine.parseSubcommand(
            "shot",
            arguments: ["card.loom", "--dark", "--library", "a.json", "--library", "b.json", "--rtl", "out.png", "--json"],
            allowed: ["--library", "--scenario"],
            flags: ["--dark", "--rtl"],
            command: "loomc"
        )
        XCTAssertTrue(parsed.wantsJSON)
        XCTAssertEqual(parsed.positionals, ["card.loom", "out.png"])
        XCTAssertEqual(parsed.libraries, ["a.json", "b.json"])
        XCTAssertEqual(parsed.flags, ["--dark", "--rtl"])
        XCTAssertThrowsError(try LoomPortableCommandLine.parseSubcommand("shot", arguments: ["--scenario", "a", "--scenario", "b"], allowed: ["--scenario"], command: "loomc"))
        XCTAssertThrowsError(try LoomPortableCommandLine.parseSubcommand("shot", arguments: ["--bogus"], allowed: ["--scenario"], command: "loomc"))
    }
}
