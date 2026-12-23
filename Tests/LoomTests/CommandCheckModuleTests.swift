#if canImport(AppKit)
import Foundation
import LoomTools
import XCTest

final class CommandCheckModuleTests: XCTestCase {
    func testCheckAcceptsViewlessModuleWhileCheckingModuleErrors() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-check-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        addTeardownBlock { try FileManager.default.removeItem(at: folder) }

        let screen = folder.appendingPathComponent("Screen.loom")
        let parts = folder.appendingPathComponent("Parts.loom")
        let viewless = folder.appendingPathComponent("Viewless.loom")
        try """
        import parts from "./Parts.loom"
        parts.Tile()
        """.write(to: screen, atomically: true, encoding: .utf8)
        try #"component Tile { Text("Shared component") }"#.write(to: parts, atomically: true, encoding: .utf8)

        let command = LoomDeveloperCommand(currentDirectory: folder)
        let directory = command.run(["check", folder.path])
        XCTAssertTrue(directory.ok, directory.message)
        XCTAssertEqual(directory.payload["checked"] as? Int, 2)
        XCTAssertEqual(directory.payload["nodes"] as? Int, 1)

        let module = command.run(["check", parts.path])
        XCTAssertTrue(module.ok, module.message)
        XCTAssertEqual(module.payload["checked"] as? Int, 1)
        XCTAssertEqual(module.payload["nodes"] as? Int, 0)

        try "state count = 0".write(to: viewless, atomically: true, encoding: .utf8)
        let noView = command.run(["check", viewless.path])
        XCTAssertFalse(noView.ok)
        XCTAssertTrue(noView.message.contains("no views"), noView.message)

        try #"import "./Missing.loom""#.write(to: parts, atomically: true, encoding: .utf8)
        let broken = command.run(["check", parts.path])
        XCTAssertFalse(broken.ok)
        XCTAssertTrue(broken.message.contains("Missing.loom"), broken.message)
    }

    func testCheckPrintsErrorsBeforeManyWarnings() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("loom-check-order-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        addTeardownBlock { try FileManager.default.removeItem(at: folder) }

        let warnings = Array(repeating: #"    Text("\q")"#, count: 12).joined(separator: "\n")
        try "VStack {\n\(warnings)\n}".write(to: folder.appendingPathComponent("a.loom"), atomically: true, encoding: .utf8)
        try #"Text(missing)"#.write(to: folder.appendingPathComponent("b.loom"), atomically: true, encoding: .utf8)

        let result = LoomDeveloperCommand(currentDirectory: folder).run(["check", "."])
        XCTAssertFalse(result.ok, result.message)
        XCTAssertTrue(result.message.contains("b.loom"), result.message)
    }
}
#endif
