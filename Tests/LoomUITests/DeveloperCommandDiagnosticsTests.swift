import AppKit
@testable import LoomCore
import LoomCompiler
@_spi(LoomDesktop) @testable import LoomTools
import LoomUI
import XCTest

final class DeveloperCommandDiagnosticsTests: XCTestCase {
    private func workspace() throws -> URL {
        let url = try temporaryFolder()
        return url
    }

    private func write(_ name: String, _ source: String, to folder: URL) throws {
        try source.write(to: folder.appendingPathComponent(name), atomically: true, encoding: .utf8)
    }

    private func brokenScreen() throws -> URL {
        let folder = try workspace()
        try write("a.screen.loom", "state status = 1\n\nVStack {\n    Progress(Double(status) / 3.0)\n}\n", to: folder)
        try write("a.screen.mock.json", "{\"scenarios\": {\"dark\": {\"theme\": \"dark\"}}}\n", to: folder)
        try write("a.screen.test.loom", "test \"t\" { expect(true) }\n", to: folder)
        return folder
    }

    func testNativeCommandPointsToLoomTools() {
        let cli = LoomDeveloperCommand()
        let help = cli.run(["help"]).message
        let wrapperHelp = LoomDeveloperCommand(program: "loom").run(["help"]).message
        for command in ["test", "tree", "run", "budget", "profile", "validate", "query", "record", "shot", "bench"] {
            let outcome = cli.run([command, "--json"])
            let message = "Run this command with loom-tools \(command)"
            XCTAssertFalse(outcome.ok)
            XCTAssertEqual(outcome.exitCode, 2)
            XCTAssertEqual(outcome.payload["error"] as? String, message)
            XCTAssertEqual(LoomPortableCommandLine.format(outcome, wantsJSON: false).stderr, message + "\n")
            XCTAssertTrue(help.contains("\n  loom-tools \(command) "))
            XCTAssertFalse(help.contains("\n  loomc \(command) "))
            XCTAssertTrue(wrapperHelp.contains("\n  loom \(command) "))
        }
    }

    func testCheckRejectsRepositoryWithoutScreens() throws {
        let folder = try workspace()
        let cli = LoomDeveloperCommand(currentDirectory: folder)
        let args = ["check", "--repo", "."]
        let empty = cli.run(args)
        XCTAssertFalse(empty.ok)
        XCTAssertTrue(empty.message.contains("no Loom screens"))
        let screens = folder.appendingPathComponent("packages/App/Sources/App/Loom")
        try FileManager.default.createDirectory(at: screens, withIntermediateDirectories: true)
        try write("home.loom", "Text(\"Ready\")", to: screens)
        let populated = cli.run(args)
        XCTAssertTrue(populated.ok, populated.message)
        XCTAssertEqual(populated.payload["checked"] as? Int, 1)
    }

    func testAScreenErrorIsReportedOnceUnderTheScreen() throws {
        let folder = try brokenScreen()
        let result = LoomDeveloperCommand(currentDirectory: folder).run(["check", "a.screen.loom"])
        XCTAssertFalse(result.ok)
        let lines = result.message.components(separatedBy: "\n")
        XCTAssertEqual(lines.first, "Checked 1/3 files (1 screens, 2 sidecars), 1 errors, 0 warnings, 1 skipped")
        XCTAssertEqual(lines.filter { $0.contains("unknown function Double") }.count, 1)
        XCTAssertTrue(lines.contains { $0.contains("a.screen.loom:4:14 unknown function Double. Numbers need no casts") })
        XCTAssertTrue(lines.contains { $0.hasSuffix("a.screen.mock.json skipped: a.screen.loom does not compile") })
    }

    func testAMockCheckedAloneNamesTheScreen() throws {
        let folder = try brokenScreen()
        let result = LoomDeveloperCommand(currentDirectory: folder).run(["check", "a.screen.mock.json"])
        XCTAssertFalse(result.ok)
        XCTAssertTrue(result.message.contains("a.screen.loom:4:14 unknown function Double"))
        XCTAssertFalse(result.message.contains("a.screen.mock.json:"))
    }

    func testCheckReportsUnknownCommandsAndMisplacedFixtureSelection() throws {
        let folder = try workspace()
        try write("screen.loom", "Text(\"Ready\")", to: folder)
        try write("screen.test.loom", """
        test "typo" {
            exepct(true)
        }
        test "late selection" {
            expect(true)
            fixture("default")
        }
        """, to: folder)

        let cli = LoomDeveloperCommand(currentDirectory: folder)
        let report = cli.run(["check", "screen.loom"])
        XCTAssertFalse(report.ok)
        XCTAssertEqual(report.payload["checked"] as? Int, 1)
        let issues = try XCTUnwrap(report.payload["issues"] as? [[String: Any]])
        XCTAssertEqual(issues.compactMap { $0["line"] as? Int }, [2, 6])
        XCTAssertTrue(issues.allSatisfy { ($0["file"] as? String)?.hasSuffix("/screen.test.loom") == true })
        XCTAssertTrue((issues.first?["message"] as? String)?.hasPrefix("unknown test command exepct") == true)
        XCTAssertEqual(issues.last?["message"] as? String, "fixture must be the first step of a test")

        try write("screen.test.loom", """
        test "alias" { fixture("default"); expect(true) }
        test "canonical" { scenario("default"); expect(true) }
        """, to: folder)
        XCTAssertTrue(cli.run(["check", "screen.loom"]).ok)
        let tested = try LoomDeveloperTools().test(folder.appendingPathComponent("screen.loom"))
        XCTAssertEqual(tested.passed, 2, tested.summary)
    }

    func testCheckReportsOnlyLiteralLocalizationReferencesInSourceOrder() throws {
        let folder = try workspace()
        try write("values.plist", "<plist version=\"1.0\"><dict><key>Known</key><string>Known value</string></dict></plist>", to: folder)
        try write("localized.loom", #"""
        state suffix = "Value"
        VStack {
            Text(l10n("Known"))
            Text(tr("Missing.First"))
            Text(l10n("Dynamic.\(suffix)"))
            Text(l10n("Missing.Second", suffix))
        }
        """#, to: folder)
        let profile = LoomHostProfile.current
        var tooling = profile.tooling
        tooling.stringsPath = "values.plist"
        LoomHostProfile.current = profile.with(tooling: tooling)
        defer { LoomHostProfile.current = profile }

        let command = LoomDeveloperCommand(currentDirectory: folder)
        let result = command.run(["check", "localized.loom", "--repo", "."])
        XCTAssertFalse(result.ok)
        let localizationIssues = (result.payload["issues"] as? [[String: Any]] ?? []).filter {
            ($0["message"] as? String)?.hasPrefix("unknown localization key") == true
        }
        XCTAssertEqual(localizationIssues.compactMap { $0["line"] as? Int }, [4, 6])
        XCTAssertEqual(localizationIssues.compactMap { $0["message"] as? String }, [
            "unknown localization key Missing.First", "unknown localization key Missing.Second"
        ])
    }

    func testATestRunNamesTheScreenThatDoesNotCompile() throws {
        let folder = try brokenScreen()
        let report = try LoomDeveloperTools().test(folder.appendingPathComponent("a.screen.loom"))
        XCTAssertEqual(report.tests.count, 1)
        let result = try XCTUnwrap(report.tests.first)
        XCTAssertTrue(result.file.hasSuffix("a.screen.loom"))
        XCTAssertEqual(result.line, 4)
        XCTAssertEqual(result.name, "a.screen.test.loom did not run, the screen does not compile")
        XCTAssertEqual(result.error?.hasPrefix("unknown function Double. Numbers need no casts"), true)
    }

    func testGraphRejectsMalformedPaginationInsteadOfUsingDefaults() throws {
        let cli = LoomDeveloperCommand(currentDirectory: try workspace())
        let args = ["graph", "component", "--repo", "."]
        XCTAssertTrue(cli.run(args).ok)
        XCTAssertTrue(cli.run(args + ["--offset", "0", "--limit", "1"]).ok)
        for option in ["--limit", "--offset"] {
            for value in ["1.5", String(Int.max) + "0"] {
                let result = cli.run(args + [option, value])
                XCTAssertFalse(result.ok)
                XCTAssertEqual(result.payload["error"] as? String, "\(option) takes an integer")
            }
        }
    }

    func testDeveloperCommandsAcceptSeveralExplicitLibraryManifests() throws {
        let folder = try workspace()
        try write("host.json", """
        {"name": "host", "summary": "Host actions", "functions": [
          {"name": "host.send", "parameters": [], "optional": 0, "kind": "action", "access": "public", "summary": "Send"}
        ]}
        """, to: folder)
        try write("stats.json", """
        {"name": "stats", "summary": "Test metrics", "functions": [
          {"name": "stats.record", "parameters": [], "optional": 0, "kind": "action", "access": "public", "summary": "Record"}
        ]}
        """, to: folder)
        try write("screen.loom", """
        import host
        import stats
        Button("Send") { host.send(); stats.record() }.id("send")
        """, to: folder)
        try write("screen.test.loom", """
        test "sends and records" { tap("send"); expectCall("host.send"); expectCall("stats.record") }
        """, to: folder)

        let command = LoomDeveloperCommand(currentDirectory: folder)
        let options = ["--library", "host.json", "--library", "stats.json", "--trust", "untrusted"]
        let checked = command.run(["check", "screen.loom"] + options)
        XCTAssertTrue(checked.ok, checked.message)

        let missing = command.run(["check", "screen.loom"] + options + ["--library"])
        XCTAssertFalse(missing.ok)
        XCTAssertEqual(missing.message, "--library requires one value")
        let duplicate = command.run(["check", "screen.loom"] + options + ["--trust", "app"])
        XCTAssertFalse(duplicate.ok)
        XCTAssertEqual(duplicate.message, "--trust requires one value")
    }

    func testDocsPreludeWithoutAHostProfileExplainsAndSucceeds() throws {
        let folder = try workspace()
        let result = LoomDeveloperCommand(currentDirectory: folder).run(["docs", "prelude", "--json"])
        XCTAssertTrue(result.ok)
        XCTAssertTrue(try XCTUnwrap(result.payload["text"] as? String).hasPrefix("No host profile is loaded"))
        XCTAssertFalse(LoomDeveloperCommand(currentDirectory: folder).run(["docs", "nosuch", "--json"]).ok)
    }

    func testSwipeRunsTheRowsRevealAction() throws {
        let folder = try workspace()
        try write("rows.loom", """
        state items = [["id": 1, "title": "One"], ["id": 2, "title": "Two"], ["id": 3, "title": "Three"]]
        state archived = []
        ScrollView {
            List {
                for item in items key item.id {
                    HStack { Text(item.title).id("title-\\(item.id)"); Spacer() }.padding(12).fillWidth().id("row-\\(item.id)")
                        .reveal(leading: [["id": "archive", "title": "Archive"]], trailing: [["id": "delete", "title": "Delete", "color": .red]]) {
                            if action == "delete" { items = filter(items, i => i.id != item.id) }
                            if action == "archive" { archived.append(item.id) }
                        }
                }
            }
        }.frame(height: 300)
        """, to: folder)
        try write("rows.test.loom", """
        test "delete" { swipe("row-2", "delete"); expect(count(state("items")) == 2 && !element("row-2").exists && element("row-3").exists) }
        test "archive from a child id" { swipe("title-1", "archive"); expect(state("archived") == [1] && count(state("items")) == 3) }
        test "unknown option" { swipe("row-1", "pin") }
        test "no reveal" { swipe("nothing", "delete") }
        """, to: folder)
        let report = try LoomDeveloperTools().test(folder.appendingPathComponent("rows.loom"))
        let errors = Dictionary(uniqueKeysWithValues: report.tests.map { ($0.name, $0.error) })
        XCTAssertEqual(errors["delete"], .some(nil))
        XCTAssertEqual(errors["archive from a child id"], .some(nil))
        XCTAssertEqual(errors["unknown option"], "#row-1 has no swipe action \"pin\"; its actions: archive, delete")
        XCTAssertEqual(errors["no reveal"]??.hasPrefix("cannot swipe #nothing: no element has this id."), true)
    }

    func testAScenarioSwipesAndMovesARowOfALazyList() throws {
        let folder = try workspace()
        try write("lazy.loom", """
        state log = "none"
        ScrollView {
            List {
                for n in range(0, 200) key n {
                    Text("Item \\(n)").padding(12).id("item-\\(n)")
                        .reveal(trailing: [["id": "delete", "title": "Delete"]]) { log = "\\(action) \\(n)" }
                }.onMove { log = "moved \\(from) \\(to)" }
            }
        }.frame(height: 200)
        """, to: folder)
        let tools = LoomDeveloperTools()
        let document = try tools.compile(folder.appendingPathComponent("lazy.loom"))
        func log(_ actions: [[String: Value]]) throws -> String? {
            var scenario = LoomScenario()
            scenario.actions = actions.map { .record($0) }
            let session = try tools.makeSession(document, scenario: scenario)
            try session.playScenario()
            return session.view.runtime.value(of: "log")?.text
        }
        XCTAssertEqual(try log([["swipe": .list([.string("item-1"), .string("delete")])]]), "delete 1")
        XCTAssertEqual(try log([["move": .list([.string("item-0"), .int(3)])]]), "moved 0 3")
        XCTAssertEqual(try log([["scroll": .int(1500)], ["move": .list([.string("item-35"), .int(0)])]]), "moved 35 0")
        XCTAssertThrowsError(try log([["move": .list([.string("item-0"), .int(500)])]])) {
            XCTAssertEqual(String(describing: $0), "cannot move #item-0: index 500 is outside 0…199, where its row can move")
        }
    }

    func testTapTypeAndFocusSayWhyTheyCannotAct() throws {
        let folder = try workspace()
        try write("far.loom", """
        state name = ""
        state on = false
        VStack(spacing: 0) {
            Text("label").id("label")
            Text("ghost").opacity(0).onTap { on = true }.id("ghost")
            TextField("Name", text: $name).disabled(true).id("locked")
            ScrollView {
                VStack { Rect().frame(height: 150); Button("Inside") { on = true }.id("inside") }
            }.frame(height: 100).id("list")
            Rect().frame(height: 600)
            Button("Far") { on = true }.id("far")
        }
        """, to: folder)
        try write("far.mock.json", "{\"width\": 300, \"height\": 300}\n", to: folder)
        try write("far.test.loom", """
        test "missing" { tap("nope") }
        test "far" { tap("far") }
        test "clipped" { tap("inside") }
        test "label" { tap("label") }
        test "ghost" { tap("ghost") }
        test "type label" { type("label", "x") }
        test "type locked" { type("locked", "x") }
        test "focus far" { focus("far") }
        """, to: folder)
        let report = try LoomDeveloperTools().test(folder.appendingPathComponent("far.loom"))
        let errors = Dictionary(uniqueKeysWithValues: report.tests.map { ($0.name, $0.error ?? "") })
        XCTAssertTrue(errors["missing"]!.hasPrefix("cannot tap #nope: no element has this id."), errors["missing"]!)
        XCTAssertTrue(errors["far"]!.hasPrefix("cannot tap #far: it is outside the 300×300 viewport"), errors["far"]!)
        XCTAssertTrue(errors["clipped"]!.hasPrefix("cannot tap #inside: it is clipped by #list"), errors["clipped"]!)
        XCTAssertTrue(errors["label"]!.hasPrefix("cannot tap #label: it does not respond to taps"), errors["label"]!)
        XCTAssertEqual(errors["ghost"], "cannot tap #ghost: it is hidden or fully transparent")
        XCTAssertEqual(errors["type label"], "cannot type into #label: it is not a TextField or SearchField")
        XCTAssertEqual(errors["type locked"], "cannot type into #locked: it is disabled")
        XCTAssertTrue(errors["focus far"]!.hasPrefix("cannot focus #far: it is outside the 300×300 viewport"), errors["focus far"]!)
    }

    func testDiffRejectsInvalidTolerancesAndKeepsFractionalPoints() throws {
        let folder = try workspace()
        try write("before.json", #"[{"frame":[0,0,10,10]}]"#, to: folder)
        try write("after.json", #"[{"frame":[0.5,0,10,10]}]"#, to: folder)
        let cli = LoomDeveloperCommand(currentDirectory: folder)
        let args = ["diff", "before.json", "after.json"]
        XCTAssertEqual((cli.run(args).payload["changes"] as? [[String: Any]])?.count, 1)
        XCTAssertEqual((cli.run(args + ["--points", "0.5"]).payload["changes"] as? [[String: Any]])?.count, 0)
        for value in ["nan", "inf", "-1", "abc"] {
            let result = cli.run(args + ["--points", value])
            XCTAssertFalse(result.ok)
            XCTAssertTrue(result.message.contains("--points"))
        }
        for value in ["-1", "0.5"] {
            let result = cli.run(args + ["--color", value])
            XCTAssertFalse(result.ok)
            XCTAssertTrue(result.message.contains("--color"))
        }
    }

    func testNewWritesIntoTheFolderOfItsPath() throws {
        let folder = try workspace()
        try FileManager.default.createDirectory(at: folder.appendingPathComponent("screens"), withIntermediateDirectories: true)
        let cli = LoomDeveloperCommand(currentDirectory: folder)
        let created = cli.run(["new", "screen", "screens/orders.list"])
        XCTAssertTrue(created.ok, created.message)
        for name in ["orders.list.loom", "orders.list.test.loom", "orders.list.mock.json"] {
            XCTAssertTrue(FileManager.default.fileExists(atPath: folder.appendingPathComponent("screens/\(name)").path), name)
        }
        let tested = try LoomDeveloperTools().test(folder.appendingPathComponent("screens/orders.list.loom"))
        XCTAssertEqual(tested.failed, 0, tested.summary)
        XCTAssertTrue(cli.run(["new", "screen", "missing/deeper/orders"]).ok)
        XCTAssertTrue(FileManager.default.fileExists(atPath: folder.appendingPathComponent("missing/deeper/orders.loom").path))
        XCTAssertTrue(cli.run(["new", "screen", "plain"]).message.hasPrefix("Created plain.loom, plain.test.loom"))
    }

    func testDeveloperCommandSharesPreludeContractsAndProfileDocsWithPortableCLI() throws {
        let folder = try workspace()
        try write("prelude.loom", "component Chip(title) { Text(title).id(\"chip\") }\n", to: folder)
        try write("card.loom", "VStack { Chip(title: \"Ready\").id(\"card\") }\n", to: folder)
        let cli = LoomDeveloperCommand(currentDirectory: folder)

        XCTAssertFalse(cli.run(["check", "card.loom"]).ok)
        let checked = cli.run(["check", "card.loom", "--prelude", "prelude.loom"])
        XCTAssertTrue(checked.ok, checked.message)

        let edited = cli.run(["ast", "card.loom", #"[{"op":"addModifier","element":"card","value":"padding(6)"}]"#, "--prelude", "prelude.loom"])
        XCTAssertTrue(edited.ok, edited.message)
        XCTAssertTrue((edited.payload["source"] as? String)?.contains(".padding(6)") == true)

        let screens = folder.appendingPathComponent("packages/App/Sources/App/Loom")
        try FileManager.default.createDirectory(at: screens, withIntermediateDirectories: true)
        try write("home.loom", "VStack { Chip(title: \"Home\") }\n", to: screens)
        let graph = cli.run(["graph", "Chip", "--repo", folder.path, "--prelude", "prelude.loom"])
        XCTAssertTrue(graph.ok, graph.message)
        XCTAssertEqual((graph.payload["users"] as? [[String: Any]])?.compactMap { $0["screen"] as? String }, ["home"])

        let profile = LoomHostProfile(
            name: "ChipHost",
            prelude: { "component Chip(title) { Text(title).id(\"chip\") }\n" },
            preludeDocs: { "# Chip prelude\n\nUse `Chip(title)` for labels.\n" },
            libraries: { .standard }
        )
        let profileDir = folder.appendingPathComponent("chip-profile")
        try LoomHostProfileFile.write(profile, to: profileDir)
        let docsPrelude = cli.run(["docs", "prelude", "--profile", profileDir.path, "--json"])
        XCTAssertTrue(docsPrelude.ok, docsPrelude.message)
        XCTAssertTrue((docsPrelude.payload["text"] as? String)?.contains("Chip(title)") == true)
        var referenceText = ""
        for part in 1...8 where !referenceText.contains("Chip(") {
            let args = part == 1 ? ["docs", "reference", "--prelude", "prelude.loom", "--json"] : ["docs", "reference", "\(part)", "--prelude", "prelude.loom", "--json"]
            let page = cli.run(args)
            if page.ok, let text = page.payload["text"] as? String { referenceText += text }
        }
        XCTAssertTrue(referenceText.contains("Chip("))

        let badNew = cli.run(["new"])
        XCTAssertFalse(badNew.ok)
        XCTAssertTrue(badNew.message.contains("wrong number of arguments"), badNew.message)
    }
}
