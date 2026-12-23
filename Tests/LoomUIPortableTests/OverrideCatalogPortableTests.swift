import Foundation
@testable import LoomUI
import XCTest

final class OverrideCatalogPortableTests: XCTestCase {
    func testScreenIDAndOverrideFileRules() {
        XCTAssertTrue(LoomScreenID.isValid("news.home"))
        XCTAssertFalse(LoomScreenID.isValid("../news"))
        XCTAssertFalse(LoomScreenID.isValid("components"))
        XCTAssertEqual(LoomOverrideFileRules.screenId(ofFile: "news.home.loom"), "news.home")
        XCTAssertEqual(LoomOverrideFileRules.screenId(ofFile: "news.home.loom.record.sig"), "news.home")
        XCTAssertNil(LoomOverrideFileRules.screenId(ofFile: "news.home.default.loom"))
        XCTAssertEqual(LoomOverrideFileRules.defaultCoalescing, 0.15)
    }

    func testLocalImportGraphAndSensitivityRules() {
        XCTAssertEqual(LoomSourceCatalog.localImports(in: "import \"./a.loom\"\nimport \"./b.loom\"\nimport \"./a.loom\""), ["a", "b"])
        XCTAssertTrue(LoomSourceCatalog.isSensitive("meta sensitive = true"))
        XCTAssertFalse(LoomSourceCatalog.isSensitive("meta sensitive = false"))
    }
}
