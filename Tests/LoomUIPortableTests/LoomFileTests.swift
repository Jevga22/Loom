@testable import LoomUI
import XCTest

final class LoomFileTests: XCTestCase {
    func testAcceptsOnlyLoomSourceNames() {
        XCTAssertTrue(LoomFile.canOpen(fileName: "screen.loom"))
        XCTAssertTrue(LoomFile.canOpen(fileName: "screen.LOOM"))
        XCTAssertTrue(LoomFile.canOpen(fileName: "screens/main.loom"))
        XCTAssertFalse(LoomFile.canOpen(fileName: "screen.loomb"))
        XCTAssertFalse(LoomFile.canOpen(fileName: "loom"))
        XCTAssertFalse(LoomFile.canOpen(fileName: "loom/screen"))
        XCTAssertFalse(LoomFile.canOpen(fileName: ".loom"))
    }
}
