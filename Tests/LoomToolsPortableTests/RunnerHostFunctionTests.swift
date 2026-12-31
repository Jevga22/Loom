import Foundation
import LoomCompiler
@_spi(LoomTools) import LoomCore
@testable import LoomTools
import LoomUI
import XCTest

final class RunnerHostFunctionTests: XCTestCase {
    func testTheRustRunnerAsksSwiftForItsOwnPureFunctions() throws {
        let price = LoomFunction("price", ["item"], parameterTypes: ["string"], returnType: "string",
                                 example: "shop.price(\"tea\")", summary: "Formats a price.")
        let libraries = LoomLibraries([LoomLibrary(name: "shop", summary: "Sample shop helpers.", functions: [price])])
        let caller = Thread.current
        var asked: [String] = []
        libraries.implement("shop.price") { arguments in
            XCTAssertTrue(Thread.current === caller)
            asked.append(arguments.first?.asString ?? "")
            return .string("$" + (arguments.first?.asString ?? ""))
        }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-runner-host-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        try "import shop\nText(shop.price(\"7\")).id(\"price\")".write(to: folder.appendingPathComponent("card.loom"), atomically: true, encoding: .utf8)
        let test = folder.appendingPathComponent("card.test.loom")
        try "test \"the price is the host's\" {\n    expect(element(\"price\").text == \"$7\")\n}\n".write(to: test, atomically: true, encoding: .utf8)

        var request: [String: Any] = ["path": test.path, "libraries": try libraries.libraries.values.map {
            try JSONSerialization.jsonObject(with: LoomLibraryManifest.data($0))
        }]
        func passed() throws -> Int? {
            let report = try JSONSerialization.jsonObject(with: LoomToolRequest.run("test", request))
            return (report as? [String: Any])?["passed"] as? Int
        }
        XCTAssertEqual(try passed(), 0, "without a host the function answers nothing")
        XCTAssertEqual(asked, [])

        let host = LoomFunctionHost(libraries: libraries)
        request["host"] = Int(try XCTUnwrap(host.id))
        XCTAssertEqual(try passed(), 1)
        XCTAssertEqual(Set(asked), ["7"])
        withExtendedLifetime(host) {}

        // The same through the developer tools, on a text that is not the one on disk.
        asked = []
        let tools = LoomDeveloperTools()
        let source = "import shop\nText(shop.price(\"7\") + \"!\").id(\"price\")"
        let report = try tools.runnerTest(fixture: test, source: source, registry: libraries)
        XCTAssertEqual(report.passed, 0)
        XCTAssertEqual(report.tests.first?.error?.contains("$7!"), true, report.summary)
        XCTAssertEqual(Set(asked), ["7"])
        let budget = try tools.runnerBudget(screen: folder.appendingPathComponent("card.loom"), source: source, registry: libraries)
        XCTAssertEqual(budget["kind"] as? String, "screen")
        XCTAssertNotNil(budget["regressions"] as? [String])
    }

    func testTheRustRunnerTakesItsTextSizesFromTheHost() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-runner-text-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        try "VStack { Text(\"Wide letters: WWWW\").id(\"title\") }".write(to: folder.appendingPathComponent("card.loom"), atomically: true, encoding: .utf8)
        let test = folder.appendingPathComponent("card.test.loom")
        try "test \"the letters are not the runner's own\" {\n    expect(element(\"title\").frame.width > 0 && element(\"title\").frame.width != 126 && element(\"title\").frame.height > 0)\n}\n".write(to: test, atomically: true, encoding: .utf8)

        var request: [String: Any] = ["path": test.path]
        func passed() throws -> Int? {
            let report = try JSONSerialization.jsonObject(with: LoomToolRequest.run("test", request))
            return (report as? [String: Any])?["passed"] as? Int
        }
        XCTAssertEqual(try passed(), 0, "without a host a letter is 7 points wide")
        let silent = LoomFunctionHost(libraries: LoomLibraries([]))
        request["host"] = Int(try XCTUnwrap(silent.id))
        request["measures"] = silent.measures
        XCTAssertEqual(try passed(), 0, "a host without a text system leaves the runner its letters")
        let host = LoomFunctionHost(libraries: LoomLibraries([]), text: TextSystem(theme: .light))
        request["host"] = Int(try XCTUnwrap(host.id))
        request["measures"] = host.measures
        XCTAssertEqual(try passed(), 1)
        withExtendedLifetime((silent, host)) {}
    }

    func testTheRustRunnerMeasuresTextAsTheSwiftRunnersLivePageDoes() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-runner-live-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let source = "import text\nVStack { Text(\"Wide letters: WWWW iiii\").id(\"title\")\n    Text(\"Second line\").font(size: 24, weight: .bold).id(\"big\")\n    Text(\"\\(text.measure(\"Wide letters: WWWW iiii\", 13)[0])\").id(\"asked\") }"
        try source.write(to: folder.appendingPathComponent("card.loom"), atomically: true, encoding: .utf8)
        let test = folder.appendingPathComponent("card.test.loom")
        try """
        test "a text" {
            expect(element("title").frame == ["x": -1, "y": 0, "width": 0, "height": 0])
        }
        test "a bigger text" {
            expect(element("big").frame == ["x": -1, "y": 0, "width": 0, "height": 0])
        }
        test "a measurement" {
            expect(element("asked").text == "")
        }
        """.write(to: test, atomically: true, encoding: .utf8)
        let tools = LoomDeveloperTools()
        let live = try tools.test(test).tests.map(\.error)
        let runner = try tools.runnerTest(fixture: test, source: source, registry: .standard).tests.map(\.error)
        XCTAssertEqual(live.count, 3)
        XCTAssertEqual(runner, live)
    }

    #if canImport(AppKit) && canImport(CoreText)
    func testTheRustRunnerHasTheLinesInkAndFontOfAText() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-runner-lines-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let test = folder.appendingPathComponent("card.test.loom")
        try """
        test "a text function of a test" {
            expect(count(rows()) == 2 && rows()[0].ink != nil && rows()[0].baseline > 0)
            expect(count(ink()) == 4 && face().ascender > 0)
        }
        test "a text function of the screen" {
            expect(element("rows").text == "2")
        }
        """.write(to: test, atomically: true, encoding: .utf8)
        let source = "import text\nfunc rows() = text.lines(\"Wide letters and more\", 13, 80)\nfunc ink() = text.ink(\"Ag\", 13)\nfunc face() = text.font(13)\nText(\"\\(count(filter(rows(), r => r.ink != nil)))\").id(\"rows\")"
        try source.write(to: folder.appendingPathComponent("card.loom"), atomically: true, encoding: .utf8)
        let report = try LoomDeveloperTools().test(test)
        XCTAssertEqual(report.passed, 2, report.summary)
    }
    #endif

    func testAnUnansweredSourceIsNamedThroughTheDeveloperTools() throws {
        let items = LoomFunction("items", kind: .source, access: .app, summary: "Items.")
        let libraries = LoomLibraries([LoomLibrary(name: "shop", summary: "Sample shop helpers.", functions: [items])])
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-runner-notes-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let test = folder.appendingPathComponent("card.test.loom")
        try "test \"a card\" {\n    expect(element(\"a\").exists)\n}\n".write(to: test, atomically: true, encoding: .utf8)
        let source = "import shop\nstate items = [] from shop.items()\nText(\"a\").id(\"a\")"
        let report = try LoomDeveloperTools().runnerTest(fixture: test, source: source, registry: libraries)
        XCTAssertEqual(report.passed, 1, report.summary)
        XCTAssertEqual(report.tests.first?.notes, ["no answer given for `shop.items`"])
    }
}
