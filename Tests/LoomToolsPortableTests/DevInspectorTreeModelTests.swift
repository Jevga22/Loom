#if DEBUG
import XCTest
@testable import LoomTools

final class DevInspectorTreeModelTests: XCTestCase {
    func testFramesAndDepthLimitedTree() throws {
        let bounds = CGRect(x: -2_000_000, y: 1.26, width: 3_000_000, height: 10)
        XCTAssertEqual(DevInspectorTree.frameArray(bounds), [-1_000_000, 1.3, 1_000_000, 10])
        let tree = DevInspectorTree.tree(title: "Demo", bounds: .zero, screen: "home", depth: 1, items: [
            ["depth": 1, "id": "name", "frame": [1, 2, 3, 4]],
            ["depth": 2, "id": "hidden"],
            ["id": "other", "frame": [5]]
        ], convert: { $0.offsetBy(dx: 5, dy: -2) }, flags: { $0 == "name" ? (true, false, true) : nil })
        XCTAssertEqual(tree["title"] as? String, "Demo")
        XCTAssertEqual(tree["screen"] as? String, "home")
        XCTAssertEqual(tree["frame"] as? [Double], [5, -2, 0, 0])
        let items = try XCTUnwrap(tree["elements"] as? [[String: Any]])
        XCTAssertEqual(items.compactMap { $0["id"] as? String }, ["name", "other"])
        let first = try XCTUnwrap(items.first)
        XCTAssertEqual(first["frame"] as? [Double], [6, 0, 3, 4])
        XCTAssertEqual(first["disabled"] as? Bool, true)
        XCTAssertNil(first["focused"])
        XCTAssertEqual(first["offscreen"] as? Bool, true)
        XCTAssertEqual(items.last?["frame"] as? [Int], [5])
    }

    func testLegacyItemOmitsEmptyFieldsAndLimitsText() {
        let item = DevInspectorTree.legacyItem(name: "Field", depth: 2, frame: .zero, identifier: "", text: String(repeating: "a", count: 210), loom: false)
        XCTAssertEqual((item["text"] as? String)?.count, 200)
        XCTAssertNil(item["axid"])
        XCTAssertNil(item["loom"])
    }
}
#endif
