import Foundation
import LoomCore
import XCTest
@testable import LoomDesktop

final class ModuleFolderTests: XCTestCase {
    func testScreensImportFromTheWholeEnclosingLoomFolder() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        func page(in folder: String) throws -> String {
            let pages = root.appendingPathComponent("\(folder)/pages")
            try FileManager.default.createDirectory(at: pages, withIntermediateDirectories: true)
            try #"component Tile(text) { Text(text) }"#
                .write(to: root.appendingPathComponent("\(folder)/parts.loom"), atomically: true, encoding: .utf8)
            let page = pages.appendingPathComponent("home.loom")
            try "import parts from \"../parts.loom\"\nparts.Tile(text: \"Ready\")".write(to: page, atomically: true, encoding: .utf8)
            return page.path
        }

        XCTAssertEqual(try Screen(Options([page(in: "Loom")])).runtime.root.style.text, "Ready")
        XCTAssertThrowsError(try Screen(Options([page(in: "Screens")]))) { error in
            XCTAssertTrue("\(error)".hasSuffix("home.loom:1:8: ../parts.loom: module path leaves the source directory"), "\(error)")
        }
    }
}
