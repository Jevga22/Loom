import LoomCore
@testable import LoomUI
import XCTest

final class DocumentModalViewPolicyTests: XCTestCase {
    func testChromeOverridesRoutingAndResize() {
        let store = LoomDocumentModalImageStore<String>()
        store.base = { $0 }
        store.images["icon"] = "custom"
        XCTAssertEqual(store.image(named: "icon"), "custom")
        XCTAssertEqual(store.image(named: "other"), "other")
        typealias Policy = LoomDocumentModalViewPolicy
        XCTAssertTrue(Policy.passesThrough(redirectsMouse: true, hitsChrome: true))
        XCTAssertFalse(Policy.passesThrough(redirectsMouse: true, hitsChrome: false))
        XCTAssertFalse(Policy.blocksScroll(redirectsMouse: true))
        XCTAssertTrue(Policy.blocksScroll(redirectsMouse: false))
        let values = Policy.resizeStateValues(size: CGSize(width: 41.5, height: 23))
        XCTAssertEqual(values.map { $0.0 }, ["bw", "bh"])
        XCTAssertEqual(values.map { $0.1 }, [.double(41.5), .double(23)])
    }
}
