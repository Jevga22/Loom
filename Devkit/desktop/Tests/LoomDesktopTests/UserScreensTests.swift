import LoomCompiler
import LoomCore
@testable import LoomUI
import XCTest

final class UserScreensTests: XCTestCase {
    func testAChangedImportIsCheckedForEachFileInTheFolder() throws {
        let cache = LoomOverrideCompileCache()
        var title = "first"
        let resolve: LoomModuleResolver = { path, importer in
            LoomModuleSource(id: path, text: importer == "/a/row.loom" ? title : "first")
        }
        func screen(_ prelude: String) throws -> Document {
            try cache.document(id: "page", source: Data(), prelude: prelude, trust: .user, modules: resolve) { modules in
                let read = try XCTUnwrap(modules)
                _ = try read("./title.loom", "/a/page.loom")
                let text = try read("./title.loom", "/a/row.loom").text
                return try LoomCompiler.compile("Text(\"\(text)\")")
            }
        }
        let first = try screen("é")
        XCTAssertEqual(try screen("é"), first)
        XCTAssertEqual(cache.compiles, 1)
        title = "second"
        XCTAssertNotEqual(try screen("é"), first)
        _ = try screen("e\u{301}")
        XCTAssertEqual(cache.compiles, 3)
    }
}
