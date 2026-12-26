#if os(Linux) || os(Windows)
import HostInput
import XCTest

final class HostPageKeysTests: XCTestCase {
    func testAPageLeavesOnlyAKeyThatWasPressedAndOnlyOnce() {
        var log: [String] = []
        let keys = HostPageKeys { log.append("\($0) \($1)"); return true }
        let left = "key left by the page 71"
        XCTAssertTrue(keys.hears(left))
        XCTAssertFalse(keys.takes("g", modifiers: 51))
        XCTAssertEqual(log, [])
        for _ in 0 ..< 2 { XCTAssertTrue(keys.hears(left)) }
        XCTAssertEqual(log, ["g 51"])
        XCTAssertFalse(keys.hears("71"))
    }

    func testOnlyEscapeAloneIsOfferedBeforeThePage() {
        var log: [String] = []
        let keys = HostPageKeys { log.append("\($0) \($1)"); return true }
        XCTAssertTrue(keys.takes("escape", modifiers: 33))
        for (name, modifiers) in [("escape", UInt32(18)), ("escape", 4), ("tab", 0), ("f", 0)] { XCTAssertFalse(keys.takes(name, modifiers: modifiers), name) }
        XCTAssertEqual(log, ["escape 33"])
        XCTAssertEqual([27, 70, 48, 65, 116].map(HostPageKeys.name), ["escape", "f", "0", nil, nil])
    }
}
#endif
