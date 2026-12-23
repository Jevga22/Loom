#if canImport(AppKit)
import Foundation
import LoomTools
import XCTest

final class ScenarioExpectationTests: XCTestCase {
    func testScenarioExpectEvaluatesExpressionsAgainstTheRenderedScreen() throws {
        let folder = try makeFolder()
        let mock = #"""
        {
          "scenarios": {
            "matching": {"actions": [
              {"set": {"title": "Updated"}},
              {"expect": "element(\"title\").text == \"Updated\" && state(\"title\") == \"Updated\""},
              {"expect": true}
            ]},
            "mismatch": {"actions": [
              {"expect": "element(\"title\").text == \"Missing\""}
            ]},
            "boolean-failure": {"actions": [{"expect": false}]}
          }
        }
        """#
        try mock.write(to: folder.appendingPathComponent("status.mock.json"), atomically: true, encoding: .utf8)
        let command = LoomDeveloperCommand(currentDirectory: folder)
        let matching = command.run(["tree", "status.loom", "--scenario", "matching"])
        XCTAssertTrue(matching.ok, matching.message)
        XCTAssertTrue(matching.message.contains("Updated"), matching.message)

        let mismatch = command.run(["tree", "status.loom", "--scenario", "mismatch"])
        XCTAssertFalse(mismatch.ok, mismatch.message)
        XCTAssertTrue(mismatch.message.contains(#"element("title").text is "Ready", expected "Missing""#), mismatch.message)

        let boolean = command.run(["tree", "status.loom", "--scenario", "boolean-failure"])
        XCTAssertFalse(boolean.ok)
        XCTAssertTrue(boolean.message.contains("expectation failed"), boolean.message)
    }

    func testCheckRejectsTokensAfterAScenarioExpectation() throws {
        let folder = try makeFolder()
        try #"{"actions": [{"expect": "true false"}]}"#.write(
            to: folder.appendingPathComponent("status.mock.json"), atomically: true, encoding: .utf8
        )
        let result = LoomDeveloperCommand(currentDirectory: folder).run(["check", "status.loom"])
        XCTAssertFalse(result.ok, result.message)
        XCTAssertTrue(result.message.contains("unexpected token after test expression"), result.message)
    }

    func testATapWithOneCoordinateFails() throws {
        let folder = try makeFolder()
        try #"test "half a point" { tap("title", x: 3) }"#.write(
            to: folder.appendingPathComponent("status.test.loom"), atomically: true, encoding: .utf8
        )
        try #"Text("Ready").onTap { emit("tapped") }.id("title")"#.write(
            to: folder.appendingPathComponent("status.loom"), atomically: true, encoding: .utf8
        )
        let result = LoomDeveloperCommand(currentDirectory: folder).run(["test", "status.loom"])
        XCTAssertFalse(result.ok, result.message)
        XCTAssertTrue(result.message.contains("x and y together"), result.message)
    }

    private func makeFolder() throws -> URL {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-scenario-expect-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        addTeardownBlock { try FileManager.default.removeItem(at: folder) }
        try #"state title = "Ready"; Text(title).id("title")"#.write(
            to: folder.appendingPathComponent("status.loom"), atomically: true, encoding: .utf8
        )
        return folder
    }
}
#endif
