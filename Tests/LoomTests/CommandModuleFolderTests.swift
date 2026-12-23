#if canImport(AppKit)
import Foundation
import LoomTools
import XCTest

final class CommandModuleFolderTests: XCTestCase {
    func testScreensImportFromTheWholeEnclosingLoomFolder() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("loom-folder-\(UUID().uuidString)")
        addTeardownBlock { try FileManager.default.removeItem(at: root) }
        func home(in folder: String) throws -> String {
            let pages = root.appendingPathComponent("\(folder)/pages")
            try FileManager.default.createDirectory(at: pages, withIntermediateDirectories: true)
            try #"component Tile(text) { Text(text).id("tile") }"#
                .write(to: root.appendingPathComponent("\(folder)/parts.loom"), atomically: true, encoding: .utf8)
            try #"test "tile" { expect(element("tile").text == "Ready") }"#
                .write(to: pages.appendingPathComponent("home.test.loom"), atomically: true, encoding: .utf8)
            let screen = pages.appendingPathComponent("home.loom")
            try "import parts from \"../parts.loom\"\nparts.Tile(text: \"Ready\")".write(to: screen, atomically: true, encoding: .utf8)
            return screen.path
        }
        let command = LoomDeveloperCommand(currentDirectory: FileManager.default.temporaryDirectory)

        let screen = try home(in: "Loom")
        let checked = command.run(["check", screen])
        XCTAssertTrue(checked.ok, checked.message)
        let tested = command.run(["test", screen])
        XCTAssertTrue(tested.ok, tested.message)
        XCTAssertEqual(tested.payload["passed"] as? Int, 1, tested.message)
        let tree = command.run(["tree", screen])
        XCTAssertTrue(tree.message.contains("#tile"), tree.message)

        let outside = command.run(["check", try home(in: "Screens")])
        XCTAssertFalse(outside.ok)
        XCTAssertTrue(outside.message.contains("home.loom:1:8 ../parts.loom: module path leaves the source directory"), outside.message)
    }
}
#endif
