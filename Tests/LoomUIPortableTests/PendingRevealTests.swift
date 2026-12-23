import XCTest
@testable import LoomUI

final class PendingRevealTests: XCTestCase {
    private func minimal(_ id: String = "row", edge: LoomRevealEdge = .top) -> LoomPendingReveal {
        LoomPendingReveal(id: id, mode: .minimal(edge: edge, previous: "before"))
    }

    private func centered(flash: Bool = true) -> LoomPendingReveal {
        LoomPendingReveal(id: "row", mode: .centered(flash: flash))
    }

    func testCenteredRevealIsDueOnlyWhenItsRowIsPresent() {
        XCTAssertFalse(centered().isDue(isPresent: false))
        XCTAssertTrue(centered().isDue(isPresent: true))
    }

    func testMinimalRevealTriesOnceAndThenWaitsForItsRow() {
        let pending = minimal()
        XCTAssertTrue(pending.isDue(isPresent: { XCTFail("looked up the row"); return false }()))
        XCTAssertEqual(pending.step(replacedBy: pending, isPresent: false, realizes: false), .wait)
        XCTAssertTrue(pending.waitingForLazyRows)
        XCTAssertFalse(pending.isDue(isPresent: false))
        XCTAssertTrue(pending.isDue(isPresent: true))
        XCTAssertEqual(pending.step(replacedBy: pending, isPresent: false, realizes: { XCTFail("realized while waiting"); return true }()), .wait)
        XCTAssertEqual(pending.step(replacedBy: pending, isPresent: true, realizes: false), .place(edge: .top, previous: "before"))
    }

    func testMinimalRevealRealizesAMissingRow() {
        let pending = minimal(edge: .bottom)
        XCTAssertEqual(pending.step(replacedBy: pending, isPresent: false, realizes: true), .place(edge: .bottom, previous: "before"))
        XCTAssertFalse(pending.waitingForLazyRows)
    }

    func testRecheckResumesOrDropsAMinimalReveal() {
        let pending = minimal()
        XCTAssertEqual(pending.step(replacedBy: pending, isPresent: false, realizes: false), .wait)
        XCTAssertFalse(pending.recheck(canPlace: false))
        XCTAssertTrue(pending.waitingForLazyRows)
        XCTAssertTrue(pending.recheck(canPlace: true))
        XCTAssertFalse(pending.waitingForLazyRows)
        XCTAssertTrue(centered().recheck(canPlace: { XCTFail("rechecked a centered reveal"); return false }()))
    }

    func testReplacedRevealIsScheduledAgain() {
        let pending = minimal()
        XCTAssertEqual(pending.step(replacedBy: nil, isPresent: true, realizes: true), .reschedule)
        XCTAssertEqual(pending.step(replacedBy: minimal(), isPresent: true, realizes: true), .reschedule)
        XCTAssertEqual(pending.step(replacedBy: minimal("other"), isPresent: true, realizes: true), .reschedule)
        XCTAssertEqual(centered().step(replacedBy: centered(flash: false), isPresent: true, realizes: true), .reschedule)
        XCTAssertFalse(pending.waitingForLazyRows)
    }

    func testEqualCenteredRevealTakesTheScheduledTurn() {
        XCTAssertEqual(centered(flash: false).step(replacedBy: centered(flash: false), isPresent: false, realizes: false), .center(flash: false))
    }
}
