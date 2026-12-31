import Foundation
import LoomCompiler
import LoomCore
@testable import LoomTools
import LoomUI
import XCTest

final class PortableAgentToolsTests: XCTestCase {
    private let home = "import shop\nstate count = 1\nVStack {\n    PriceTag(label: \"Tea\")\n    Text(l10n(\"Cart.Title\")).id(\"title\").padding(8)\n    Button(\"Buy\") { shop.buy(\"tea\") }\n}\n"

    private func screenPath(_ id: String) -> String { "packages/Shop/Sources/ShopUI/Loom/\(id).loom" }

    private func makeRepository() throws -> URL {
        let repo = try temporaryFolder()
        try write(screenPath("shop.home"), home, in: repo)
        try write(screenPath("shop.empty"), "Text(\"Nothing here\")\n", in: repo)
        try write("en.strings", "\"Cart.Title\" = \"Your cart\";\n\"Cart.Empty\" = \"Nothing here\";\n\"Cart.Total\" = \"Total\";\n", in: repo)
        try write("overrides/shop.empty.loom", "Text(\"Changed\")\n", in: repo)
        return repo
    }

    private var profile: LoomHostProfile {
        let shop = LoomLibrary(name: "shop", summary: "Shop helpers.", functions: [
            LoomFunction("buy", ["id"], kind: .action, access: .user, summary: "Buys an item."),
            LoomFunction("refund", ["id"], kind: .action, access: .app, summary: "Returns an item."),
        ])
        return LoomHostProfile(name: "Shop", prelude: { "let pageInset = 16\ncomponent PriceTag(label) { Text(label) }\n" }, preludeDocs: { "# Shop prelude\n" },
                               docs: ["checkout": { "# Checkout guide\n\nShow the currency.\n" }],
                               libraries: { LoomLibraries.standard.merged(with: LoomLibraries([shop])) },
                               tooling: LoomHostTooling(stringsPath: "en.strings"))
    }

    override func setUpWithError() throws {
        let saved = (LoomHostProfile.current, LoomCompilation.compile, LoomCompilation.compileWithModules)
        addTeardownBlock { (LoomHostProfile.current, LoomCompilation.compile, LoomCompilation.compileWithModules) = saved }
        LoomHostProfile.current = profile
        LoomCompilation.useCompiler { _ in nil }
    }

    private func tool(_ name: String, _ json: String? = nil, in repo: URL, ok: Bool = true, overrides: String = "overrides", file: StaticString = #filePath, line: UInt = #line) throws -> [String: Any] {
        let host = LoomEditingDirectoryHost(overrides: repo.appendingPathComponent(overrides), root: repo, profile: profile, libraries: [])
        let output = LoomEditingTools(editing: host).callJSON(name, json ?? "{}")
        let object = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(output.utf8)) as? [String: Any], file: file, line: line)
        XCTAssertEqual(object["ok"] as? Bool, ok, output, file: file, line: line)
        return object
    }

    private func failure(_ name: String, _ json: String, in repo: URL, file: StaticString = #filePath, line: UInt = #line) throws -> String {
        try XCTUnwrap(tool(name, json, in: repo, ok: false, file: file, line: line)["error"] as? String, file: file, line: line)
    }

    private func json(_ object: [String: Any]) throws -> String {
        String(decoding: try JSONSerialization.data(withJSONObject: object), as: UTF8.self)
    }

    func testTheSwiftHostAnswersTheTools() throws {
        let repo = try makeRepository()
        let schemas = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(LoomEditingTools.schemas.utf8)) as? [[String: Any]])
        XCTAssertEqual(schemas.count, 16)
        XCTAssertTrue(try XCTUnwrap(schemas[0]["description"] as? String).hasSuffix("Host topics: checkout (Checkout guide)."))
        XCTAssertEqual(try tool("loom_docs", "{\"topic\": \"prelude\"}", in: repo)["text"] as? String, "# Shop prelude\n")
        XCTAssertEqual(try tool("loom_docs", "{\"topic\": \"checkout\"}", in: repo)["text"] as? String, "# Checkout guide\n\nShow the currency.\n")
        let strings = try XCTUnwrap(tool("loom_strings", "{\"query\": \"cart\"}", in: repo)["strings"] as? [[String: String]])
        XCTAssertEqual(strings.compactMap { $0["key"] }, ["Cart.Empty", "Cart.Title", "Cart.Total"])
        let screens = try XCTUnwrap(tool("loom_list_screens", in: repo)["screens"] as? [[String: String]])
        XCTAssertEqual(screens, [["id": "shop.empty", "origin": "override"], ["id": "shop.home", "origin": "bundled"]])

        let edits = [["old": "\"Tea\"", "new": "\"Cocoa\""]]
        XCTAssertEqual(try tool("loom_edit_screen", json(["id": "shop.home", "edits": edits]), in: repo)["version"] as? Int, 1)
        XCTAssertEqual(try tool("loom_undo", "{\"id\": \"shop.home\"}", in: repo)["version"] as? Int, 0)
        XCTAssertEqual(try tool("loom_read_screen", "{\"id\": \"shop.home\"}", in: repo)["source"] as? String, home)
        let components = "let pageInset = 24\ncomponent Badge(label) { Text(label) }\n"
        XCTAssertEqual(try tool("loom_write_components", json(["source": components]), in: repo)["version"] as? Int, 1)
        XCTAssertEqual(try tool("loom_read_components", in: repo)["source"] as? String, components)
        XCTAssertEqual(try tool("loom_revert_components", in: repo)["version"] as? Int, 0)
    }

    func testTheToolsReadOnlyTheChangesThatTheAppShows() throws {
        #if os(Windows)
        throw XCTSkip("Creating symbolic links needs a privilege on Windows")
        #else
        let repo = try makeRepository()
        let secret = repo.appendingPathComponent("secret.loom")
        try Data("Text(\"secret\")".utf8).write(to: secret)
        let overrides = repo.appendingPathComponent("overrides")
        for name in ["shop.home", "components"] {
            try FileManager.default.createSymbolicLink(at: overrides.appendingPathComponent("\(name).loom"), withDestinationURL: secret)
        }
        XCTAssertEqual(try tool("loom_read_screen", "{\"id\": \"shop.home\"}", in: repo)["source"] as? String, home)
        let components = try tool("loom_read_components", in: repo)
        XCTAssertEqual(components["source"] as? String, "")
        XCTAssertEqual(components["problem"] as? String, "expected a regular Loom source file of at most 1 MiB")
        XCTAssertEqual(try tool("loom_write_components", json(["source": "let pageInset = 24\n"]), in: repo)["problem"] as? String, components["problem"] as? String)
        XCTAssertNil(try tool("loom_read_components", in: repo)["problem"])
        XCTAssertEqual(try String(contentsOf: secret, encoding: .utf8), "Text(\"secret\")")

        let screens = LoomPortableCheck.repositoryScreens(root: repo)
        let signed = LoomScreenResolver(directory: overrides, prelude: self.profile.prelude, requireSignatures: true)
        let host = LoomReadingDirectoryHost(resolver: signed, bundled: { screens }, overrides: overrides, vocabulary: .init(),
                                            context: { LoomUIContext(theme: .light, localize: { $0 }) }, strings: { [:] })
        XCTAssertEqual(host.source(of: "shop.empty"), "Text(\"Nothing here\")\n")
        XCTAssertEqual(host.screens().map(\.origin), ["override, not used", "override, not used"])
        #endif
    }

    func testGraphResumesAfterTheLastScannedScreenAndReadsComponentsOncePerRequest() throws {
        final class Host: LoomReadingDirectoryHost {
            var reads = 0
            override func components() -> String {
                reads += 1
                return super.components()
            }
        }
        let repo = try temporaryFolder()
        for index in (100...134).reversed() {
            let source = index == 101 ? "Badge(label: \"Tea\")" : index % 2 == 0 ? "PriceTag(label: \"Tea\")" : "Text(\"Tea\")"
            try write(screenPath("shop.\(index)"), source, in: repo)
        }
        let overrides = repo.appendingPathComponent("overrides")
        let screens = LoomPortableCheck.repositoryScreens(root: repo)
        let host = Host(resolver: LoomScreenResolver(directory: overrides, prelude: self.profile.prelude),
                        bundled: { screens }, overrides: overrides, vocabulary: .init(),
                        context: { LoomUIContext(theme: .light, localize: { $0 }) }, strings: { [:] })
        let tools = LoomReadingTools(reading: host)
        let first = tools.call("loom_graph", ["query": "PriceTag"])
        XCTAssertEqual(host.reads, 1)
        XCTAssertEqual(first["unavailable"] as? [String], ["shop.101"])
        XCTAssertEqual(first["scanned"] as? Int, 32)
        let next = try XCTUnwrap(first["next"] as? Int)
        XCTAssertEqual(next, 32)
        let last = tools.call("loom_graph", ["query": "PriceTag", "offset": next])
        XCTAssertEqual(host.reads, 2)
        XCTAssertEqual(last["scanned"] as? Int, 3)
        XCTAssertNil(last["next"])
        let users = try [first, last].flatMap { try XCTUnwrap($0["users"] as? [[String: Any]]) }
        XCTAssertEqual(users.compactMap { $0["screen"] as? String }, stride(from: 100, through: 134, by: 2).map { "shop.\($0)" })
        try write("overrides/components.loom", "component Badge(label) { Text(label) }", in: repo)
        let updated = tools.call("loom_graph", ["query": "Badge"])
        XCTAssertEqual(host.reads, 3)
        XCTAssertEqual((updated["users"] as? [[String: Any]])?.compactMap { $0["screen"] as? String }, ["shop.101"])
    }

    func testNumbersFromFoundationAreNotMistakenForBooleans() throws {
        let repo = try makeRepository()
        let tools = LoomReadingTools(reading: LoomReadingDirectoryHost(overrides: repo, root: nil, profile: profile, libraries: []))
        for value in [NSNumber(value: 0), NSNumber(value: 1), NSNumber(value: 1.0)] as [Any] + [0, 1, 1.0] {
            XCTAssertEqual(tools.call("loom_graph", ["query": "PriceTag", "offset": value])["ok"] as? Bool, true, "\(value)")
        }
        for value in [NSNumber(value: true), NSNumber(value: false)] as [Any] + [true, false] {
            XCTAssertEqual(tools.call("loom_graph", ["query": "PriceTag", "offset": value])["error"] as? String, "offset must be a whole number", "\(value)")
        }
    }

    func testErrorsAndTitlesReadWindowsLineEnds() throws {
        let repo = try makeRepository()
        let tools = LoomReadingTools(reading: LoomReadingDirectoryHost(overrides: repo, root: nil, profile: profile, libraries: []))
        let source = "state count = 1\r\nshop.buy(\"tea\")\r\nText(\"a\")\r\n"
        let errors = tools.compileErrors(LoomCompilation.Failure(message: "bad", line: 2, column: 1), source: source)["errors"] as? [[String: Any]]
        XCTAssertEqual((errors?.first?["text"] as? String).map { Array($0.utf8) }, Array("shop.buy(\"tea\")".utf8))
        XCTAssertEqual(LoomReadingTools.firstLine(mentioning: "shop.buy is not allowed", in: source), 2)

        let saved = LoomHostProfile.current
        LoomHostProfile.current = LoomHostProfile(name: "Shop", prelude: { "" }, docs: ["checkout": { "# Checkout guide\r\n\r\nShow the currency.\r\n" }], libraries: { .standard })
        defer { LoomHostProfile.current = saved }
        let docs = try XCTUnwrap(LoomReadingTools.specs.first { $0.name == "loom_docs" })
        XCTAssertTrue(docs.description.hasSuffix(" Host topics: checkout (Checkout guide)."))
    }

    func testAModuleErrorQuotesOneLineOfAWindowsSource() throws {
        let folder = try temporaryFolder()
        let screen = try write("news.loom", "import \"./row.loom\"\nVStack { Row() }\n", in: folder)
        try write("row.loom", "component Row() { Text(\"a\") }\n", in: folder)
        let savedCompile = LoomCompilation.compile, savedCompileWithModules = LoomCompilation.compileWithModules
        LoomCompilation.useCompiler { _ in nil }
        defer { (LoomCompilation.compile, LoomCompilation.compileWithModules) = (savedCompile, savedCompileWithModules) }
        let saved = LoomScreenResolver.sources
        let catalog = LoomSourceCatalog()
        catalog.update(screens: ["news": screen])
        LoomScreenResolver.sources = catalog
        defer { LoomScreenResolver.sources = saved }
        let host = LoomReadingDirectoryHost(overrides: folder.appendingPathComponent("overrides"), root: nil, profile: profile, libraries: [])
        let result = host.checkModule(id: "row", source: "component Line() {\r\n    Text(\"a\")\r\n}\r\n")
        let error = try XCTUnwrap((result["errors"] as? [[String: Any]])?.first)
        XCTAssertEqual(error["line"] as? Int, 2, "\(error)")
        XCTAssertEqual((error["text"] as? String).map { Array($0.utf8) }, Array("    Text(\"a\")".utf8), "\(error)")
    }

    func testScreenIdsCannotLeaveTheFolders() throws {
        let repo = try makeRepository()
        try write("secret.loom", "Text(\"secret\")\n", in: repo)
        try write("overrides/components.loom", "component Extra() { Text(\"extra\") }\n", in: repo)
        for id in ["../secret", "../../secret", "..", "/secret", "a/../../secret", "..\\secret", "components", repo.appendingPathComponent("secret").path] {
            XCTAssertEqual(try failure("loom_read_screen", try json(["id": id]), in: repo), "unknown screen \(id); see loom_list_screens")
            XCTAssertEqual(try failure("loom_check", try json(["id": id, "source": "Text(\"a\")"]), in: repo), "no screen \(id)")
        }
        let broken = try tool("loom_check", try json(["id": "../secret", "source": "Text("]), in: repo)
        XCTAssertNotNil(broken["errors"])
        XCTAssertNil(broken["diff"])
    }

    func testModulesCannotLeaveTheFolder() throws {
        let repo = try makeRepository()
        try write("packages/Shop/Sources/ShopUI/secret.loom", "component Secret() { Text(\"secret\") }\n", in: repo)
        try write(screenPath("shop.parts"), "component Part() { Text(\"part\") }\n", in: repo)
        func check(_ path: String) throws -> [String: Any] {
            let name = path.contains("secret") ? "Secret" : "Part"
            return try tool("loom_check", try json(["id": "shop.home", "source": "import \"\(path)\"\nstate count = 1\n\(name)()\n"]), in: repo)
        }
        XCTAssertNil(try check("./shop.parts.loom")["errors"])
        let escaped = try XCTUnwrap((check("../secret.loom")["errors"] as? [[String: Any]])?.first?["message"] as? String)
        XCTAssertTrue(escaped.contains("module path leaves the source directory"), escaped)
    }

    func testLinksAndSizesKeepTheLimitsOfTheScreenFolder() throws {
        #if os(Windows)
        throw XCTSkip("Creating symbolic links needs a privilege on Windows")
        #else
        let repo = try makeRepository()
        let outside = try write("outside/secret.loom", "Text(\"secret\")\n", in: temporaryFolder())
        let module = try write("outside/parts.loom", "component Part() { Text(\"secret\") }\n", in: temporaryFolder())
        let folder = repo.appendingPathComponent("packages/Shop/Sources/ShopUI/Loom")
        try FileManager.default.createSymbolicLink(at: folder.appendingPathComponent("shop.link.loom"), withDestinationURL: outside)
        try FileManager.default.createSymbolicLink(at: folder.appendingPathComponent("shop.parts.loom"), withDestinationURL: module)
        XCTAssertEqual(try failure("loom_read_screen", "{\"id\": \"shop.link\"}", in: repo), "no screen shop.link")
        let source = "import \"./shop.parts.loom\"\nstate count = 1\nPart()\n"
        let imported = try tool("loom_check", try json(["id": "shop.home", "source": source]), in: repo)
        XCTAssertNotNil(imported["errors"])

        try write(screenPath("shop.large"), "Text(\"" + String(repeating: "a", count: 1 << 20) + "\")\n", in: repo)
        XCTAssertEqual(try failure("loom_read_screen", "{\"id\": \"shop.large\"}", in: repo), "no screen shop.large")
        #endif
    }

    func testToolsKeepTheCompilerOfTheProcess() throws {
        let previous = (LoomCompilation.compile, LoomCompilation.compileWithModules)
        defer { (LoomCompilation.compile, LoomCompilation.compileWithModules) = previous }
        LoomCompilation.compile = { source, prelude, libraries, trust in
            guard !source.isEmpty else { throw LoomCompilation.Failure(message: "previous compiler") }
            return try previous.0(source, prelude, libraries, trust)
        }
        LoomCompilation.compileWithModules = nil
        XCTAssertNotNil(try tool("loom_check", "{\"source\": \"Text(\\\"a\\\")\"}", in: makeRepository())["nodes"])
        XCTAssertNil(LoomCompilation.compileWithModules)
        XCTAssertThrowsError(try LoomCompilation.compile("", nil, nil, .app)) { XCTAssertEqual("\($0)", "previous compiler") }
    }

    func testEditingToolsRejectInvalidIdsAndCreateFreshOverridesFolder() throws {
        let repo = try makeRepository()
        try write("secret.loom", "Text(\"secret\")\n", in: repo)
        for id in ["../secret", "..\\secret", "shop.gone", "components"] {
            XCTAssertEqual(try failure("loom_write_screen", try json(["id": id, "source": "Text(\"a\")"]), in: repo), "unknown screen \(id); see loom_list_screens")
            XCTAssertEqual(try failure("loom_edit_screen", try json(["id": id, "edits": [["old": "a", "new": "b"]]]), in: repo), "unknown screen \(id); see loom_list_screens")
            XCTAssertEqual(try failure("loom_revert_screen", try json(["id": id]), in: repo), "unknown screen \(id); see loom_list_screens")
        }
        for id in ["../secret", "..\\secret", "shop.gone"] {
            XCTAssertEqual(try failure("loom_history", try json(["id": id]), in: repo), "unknown screen \(id); see loom_list_screens")
            XCTAssertEqual(try failure("loom_undo", try json(["id": id]), in: repo), "unknown screen \(id); see loom_list_screens")
            XCTAssertEqual(try failure("loom_redo", try json(["id": id]), in: repo), "unknown screen \(id); see loom_list_screens")
            XCTAssertEqual(try failure("loom_goto", try json(["id": id, "version": 0]), in: repo), "unknown screen \(id); see loom_list_screens")
        }

        let coffee = home.replacingOccurrences(of: "\"Tea\"", with: "\"Coffee\"")
        _ = try tool("loom_write_screen", json(["id": "shop.home", "source": coffee]), in: repo, overrides: "fresh_overrides")
        XCTAssertEqual(try String(contentsOf: repo.appendingPathComponent("fresh_overrides/shop.home.loom"), encoding: .utf8), coffee)
    }

    func testSubclassWriteDraftOverridesEditingHostDefault() throws {
        final class DraftHost: LoomEditingDirectoryHost {
            var storedDrafts: [String: String] = [:]
            override func draft(of id: String) -> String? { storedDrafts[id] }
            override func writeDraft(id: String, source: String) -> Bool {
                storedDrafts[id] = source
                return true
            }
        }
        let repo = try makeRepository()
        let saved = (LoomCompilation.compile, LoomCompilation.compileWithModules)
        LoomCompilation.useCompiler { _ in nil }
        defer { (LoomCompilation.compile, LoomCompilation.compileWithModules) = saved }
        let overrides = repo.appendingPathComponent("overrides")
        let homeURL = repo.appendingPathComponent(screenPath("shop.home"))
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.libraries = LoomPortableCheck.buildRegistry(profile: profile, libraries: [])
        let host = DraftHost(resolver: LoomScreenResolver(directory: overrides, prelude: self.profile.prelude),
                             bundled: { ["shop.home": homeURL] }, overrides: overrides, vocabulary: .init(),
                             context: { context }, strings: { [:] })
        let tools = LoomEditingTools(editing: host)
        let edited = home.replacingOccurrences(of: "\"Tea\"", with: "\"Latte\"")
        let drafted = tools.call("loom_write_screen", ["id": "shop.home", "source": edited])
        XCTAssertEqual(drafted["ok"] as? Bool, true, "\(drafted)")
        XCTAssertEqual(drafted["draft"] as? Bool, true, "\(drafted)")
        XCTAssertEqual(drafted["installed"] as? Bool, false, "\(drafted)")
        XCTAssertEqual(host.storedDrafts["shop.home"], edited)
        XCTAssertFalse(FileManager.default.fileExists(atPath: overrides.appendingPathComponent("shop.home.loom").path))

        let applied = tools.call("loom_write_screen", ["id": "shop.home", "source": edited, "apply": true])
        XCTAssertEqual(applied["ok"] as? Bool, true, "\(applied)")
        XCTAssertEqual(applied["version"] as? Int, 1, "\(applied)")
        XCTAssertEqual(try String(contentsOf: overrides.appendingPathComponent("shop.home.loom"), encoding: .utf8), edited)
    }
}
