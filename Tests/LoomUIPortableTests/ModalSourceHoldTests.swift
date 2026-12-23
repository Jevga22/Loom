@testable import LoomUI
import XCTest

final class ModalSourceHoldTests: XCTestCase {
    private final class Source: ModalHeldSource {
        var isHidden = false
        var heldOpacity: Float?
        let hostsVisualEffect: Bool
        var changes: [Bool] = []
        var changed: () -> Void = {}

        init(effect: Bool = false, opacity: Float? = 0.7) {
            hostsVisualEffect = effect
            heldOpacity = opacity
        }

        func holdDidChange(_ isHeld: Bool) {
            changes.append(isHeld)
            changed()
        }
    }

    func testAPlainSourceTurnsClearAndGetsItsOpacityBack() {
        let source = Source(), hold = ModalSourceHold<Source>()
        hold.hold(source)
        XCTAssertTrue(hold.source === source)
        XCTAssertEqual(source.heldOpacity, 0)
        XCTAssertFalse(source.isHidden)
        hold.release()
        XCTAssertNil(hold.source)
        XCTAssertEqual(source.heldOpacity, 0.7)
        XCTAssertEqual(source.changes, [true, false])
    }

    func testASourceWithAnEffectIsHiddenAndKeepsItsOpacity() {
        for hidden in [false, true] {
            let source = Source(effect: true), hold = ModalSourceHold<Source>()
            source.isHidden = hidden
            hold.hold(source)
            XCTAssertTrue(source.isHidden)
            XCTAssertEqual(source.heldOpacity, 0.7)
            hold.release()
            XCTAssertEqual(source.isHidden, hidden)
        }
    }

    func testReleasingTwiceRestoresOnce() {
        let source = Source(), hold = ModalSourceHold<Source>()
        hold.release()
        hold.hold(source)
        hold.release()
        source.heldOpacity = 0.2
        hold.release()
        XCTAssertEqual(source.heldOpacity, 0.2)
        XCTAssertEqual(source.changes, [true, false])
    }

    func testTheSourceIsFreeBeforeItHearsAboutTheRelease() {
        let source = Source(), hold = ModalSourceHold<Source>()
        hold.hold(source)
        var held: Source? = source
        source.changed = { held = hold.source }
        hold.release()
        XCTAssertNil(held)
    }

    func testARemovedSourceIsNotKeptAlive() {
        let hold = ModalSourceHold<Source>()
        weak var removed: Source?
        do {
            let source = Source()
            removed = source
            hold.hold(source)
        }
        XCTAssertNil(removed)
        XCTAssertNil(hold.source)
        hold.release()
    }
}
