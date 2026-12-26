import LoomCore
import LoomTools
import LoomUI
import XCTest

final class InProcessDepthTests: XCTestCase {
    private func nested(_ levels: Int) -> String {
        String(repeating: "ZStack {\n", count: levels) + "Rect()\n" + String(repeating: "}\n", count: levels)
    }

    private func compile(_ levels: Int, _ trust: LoomTrust) throws -> Document {
        try LoomCompilation.inProcess(nested(levels), prelude: nil, libraries: .standard, trust: trust).document
    }

    func testOnlyDocumentsOfTheAppMayNestDeeperThanTheStrictLimit() throws {
        let deep = DecodeLimits().maxDepth + 10
        XCTAssertLessThan(deep, DecodeLimits.bundled.maxDepth)
        XCTAssertNoThrow(try compile(deep, .app))
        for trust in [LoomTrust.user, .untrusted] {
            XCTAssertNoThrow(try compile(20, trust))
            XCTAssertThrowsError(try compile(deep, trust)) { XCTAssertTrue(String(describing: $0).contains("tree too deep"), "\($0)") }
        }
    }
}
