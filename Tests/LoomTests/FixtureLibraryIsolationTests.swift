#if canImport(AppKit)
import Foundation
import LoomCore
import LoomTools
import XCTest

final class FixtureLibraryIsolationTests: XCTestCase {
    func testBatchUsesEachScreensCompanionManifest() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-fixture-libraries-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        addTeardownBlock { try FileManager.default.removeItem(at: folder) }
        try writeFixture("badge", method: "unread", label: "Unread", in: folder)
        try writeFixture("chats", method: "list", label: "Chats", in: folder)

        let command = LoomDeveloperCommand(currentDirectory: folder)
        for name in ["badge", "chats"] {
            let single = command.run(["test", "\(name).loom"])
            XCTAssertTrue(single.ok, single.message)
            XCTAssertEqual(single.payload["passed"] as? Int, 1, single.message)
        }
        let batch = command.run(["test", "."])
        XCTAssertTrue(batch.ok, batch.message)
        XCTAssertEqual(batch.payload["passed"] as? Int, 2, batch.message)
        XCTAssertEqual(batch.payload["failed"] as? Int, 0, batch.message)

        let explicit = command.run(["test", "badge.loom", "--library", "chats.libraries.json"])
        XCTAssertFalse(explicit.ok)
        XCTAssertTrue(explicit.message.contains("unknown function fixture.unread"), explicit.message)

        let registry = LoomLibraries()
        let profile = LoomHostProfile(name: "Fixture", prelude: { nil }, libraries: { registry })
        let tools = LoomDeveloperTools(profile: profile)
        XCTAssertEqual(try tools.test(folder).passed, 2)
        XCTAssertNil(registry.libraries["fixture"])
    }

    func testCheckUsesEachScreensCompanionManifest() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-fixture-check-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        addTeardownBlock { try FileManager.default.removeItem(at: folder) }
        try writeFixture("badge", method: "unread", label: "Unread", in: folder)
        try writeFixture("chats", method: "list", label: "Chats", in: folder)

        let checked = LoomDeveloperCommand(currentDirectory: folder).run(["check", "."])
        XCTAssertTrue(checked.ok, checked.message)
        XCTAssertEqual(checked.payload["checked"] as? Int, 6, checked.message)
    }

    func testALibraryManifestKeepsItsBinding() throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("loom-binding-\(UUID().uuidString).json")
        defer { try? FileManager.default.removeItem(at: file) }
        let library = LoomLibrary(name: "bound", summary: "A bound library", binding: "Feature.Session", functions: [])
        try LoomLibraryManifest.data(library).write(to: file)
        XCTAssertEqual(try LoomLibraryManifest.load(file), library)
    }

    private func writeFixture(_ screen: String, method: String, label: String, in folder: URL) throws {
        let name = "fixture.\(method)"
        let library = LoomLibrary(name: "fixture", summary: "Fixture sources", functions: [
            LoomFunction(name, kind: .source, summary: "Loads the test label"),
        ])
        try LoomLibraryManifest.data(library).write(to: folder.appendingPathComponent("\(screen).libraries.json"))
        try """
        import fixture
        state label = "Loading" from \(name)()
        Text(label).id("label")
        """.write(to: folder.appendingPathComponent("\(screen).loom"), atomically: true, encoding: .utf8)
        try """
        test "renders \(label)" {
            expect(element("label").text == "\(label)")
            expectCall("\(name)")
        }
        """.write(to: folder.appendingPathComponent("\(screen).test.loom"), atomically: true, encoding: .utf8)
        let mock = try JSONSerialization.data(withJSONObject: ["libraries": [name: ["value": label]]])
        try mock.write(to: folder.appendingPathComponent("\(screen).mock.json"))
    }
}
#endif
