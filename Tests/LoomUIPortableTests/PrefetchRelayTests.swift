import Foundation
import XCTest
@testable import LoomUI

final class PrefetchRelayTests: XCTestCase {
    private let relay = LoomPrefetchRelay<Int>(label: "loom.tests.prefetch")

    private func outcome(patience: TimeInterval = 0, accepts: (Int) -> Bool = { _ in true }) -> String {
        switch relay.take(patience: patience, where: accepts) {
        case let .ready(item): return "ready \(item)"
        case .fetching: return "fetching"
        case .none: return "none"
        }
    }

    private func waitUntilHeld() {
        let deadline = Date().addingTimeInterval(5)
        while !relay.holdsItem, Date() < deadline { Thread.sleep(forTimeInterval: 0.001) }
        XCTAssertTrue(relay.holdsItem)
    }

    func testAnItemIsHandedOutOnce() {
        XCTAssertEqual(outcome(), "none")
        relay.prefetch { 7 }
        XCTAssertEqual(outcome(patience: 5), "ready 7")
        XCTAssertEqual(outcome(), "none")
    }

    func testAnImpatientTakeLeavesASlowFetchRunning() {
        let gate = DispatchSemaphore(value: 0)
        relay.prefetch { gate.wait(); return 1 }
        XCTAssertEqual(outcome(), "fetching")
        XCTAssertEqual(outcome(patience: 0.005), "fetching")
        relay.prefetch { 2 }
        gate.signal()
        XCTAssertEqual(outcome(patience: 5), "ready 1")
        XCTAssertEqual(outcome(), "none")
    }

    func testAnItemThatNoLongerFitsIsDropped() {
        relay.prefetch { 3 }
        waitUntilHeld()
        XCTAssertEqual(outcome { $0 != 3 }, "none")
        XCTAssertFalse(relay.holdsItem)
        relay.prefetch { 4 }
        XCTAssertEqual(outcome(patience: 5), "ready 4")
    }

    func testAResetDropsHeldItemsAndFetchesInFlight() {
        relay.prefetch { 5 }
        waitUntilHeld()
        relay.reset()
        XCTAssertEqual(outcome(), "none")
        let gate = DispatchSemaphore(value: 0)
        relay.prefetch { gate.wait(); return 6 }
        relay.reset()
        gate.signal()
        XCTAssertEqual(outcome(patience: 5), "none")
    }

    func testAFailedFetchCanBeRepeated() {
        relay.prefetch { nil }
        XCTAssertEqual(outcome(patience: 5), "none")
        relay.prefetch { 8 }
        XCTAssertEqual(outcome(patience: 5), "ready 8")
    }
}
