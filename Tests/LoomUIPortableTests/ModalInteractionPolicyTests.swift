import CLoomBridge
import XCTest
@testable import LoomUI

final class ModalInteractionPolicyTests: XCTestCase {
    func testPassiveNormalization() {
        let result = loom_modal_presentation(true, true, true, true, false)
        XCTAssertFalse(result.visualEffect)
        XCTAssertFalse(result.contentBelow)
        XCTAssertFalse(result.redirectsMouse)
        XCTAssertFalse(result.releasesPointerLock)
        let active = loom_modal_presentation(true, true, true, false, false)
        XCTAssertTrue(active.visualEffect)
        XCTAssertTrue(active.contentBelow)
        XCTAssertTrue(active.redirectsMouse)
        XCTAssertTrue(active.releasesPointerLock)
    }

    func testInteractionRules() {
        XCTAssertTrue(ModalTraits(options: .preserveFocus).passive)
        XCTAssertFalse(ModalTraits().passive)
        XCTAssertTrue(loom_modal_presentation(false, false, false, false, false).blocksScroll)
        XCTAssertFalse(loom_modal_presentation(false, false, true, false, false).blocksScroll)
        XCTAssertTrue(loom_modal_visibility(false, false, false, false).blocksInput)
        XCTAssertFalse(loom_modal_visibility(false, true, false, false).blocksInput)
        XCTAssertFalse(loom_modal_visibility(false, false, true, false).blocksInput)
    }

    func testBranches() {
        XCTAssertEqual(loom_modal_placement(true, false, false).reposition, false)
        XCTAssertEqual(loom_modal_placement(true, false, false).fullScreen, true)
        XCTAssertEqual(loom_modal_placement(false, false, true).reposition, true)
        XCTAssertEqual(loom_modal_placement(false, false, true).fullScreen, false)
        XCTAssertEqual(loom_modal_placement(false, true, true).reposition, false)
        XCTAssertEqual(loom_modal_placement(false, true, true).fullScreen, false)
        XCTAssertEqual(loom_modal_placement(false, false, false).reposition, false)
        XCTAssertEqual(loom_modal_placement(false, false, false).fullScreen, false)
    }

    func testEventBindingEarlyExit() {
        let bound = loom_modal_events(true, false, true, false, false)
        XCTAssertFalse(bound.installWindowCloseObserver)
        XCTAssertFalse(bound.tryWindowEscapeHandler)
        XCTAssertFalse(bound.monitorKeys)
        XCTAssertFalse(bound.monitorPresses)
    }

    func testEventBindingBranches() {
        let passive = loom_modal_events(false, true, true, true, false)
        XCTAssertFalse(passive.installWindowCloseObserver)
        XCTAssertFalse(passive.tryWindowEscapeHandler)
        XCTAssertFalse(passive.monitorKeys)
        XCTAssertFalse(passive.monitorPresses)
        let window = loom_modal_events(false, false, true, false, false)
        XCTAssertTrue(window.installWindowCloseObserver)
        XCTAssertTrue(window.tryWindowEscapeHandler)
        XCTAssertTrue(window.monitorKeys)
        XCTAssertEqual(window.monitorPresses, false)
        let redirect = loom_modal_events(false, false, true, false, true)
        XCTAssertTrue(redirect.installWindowCloseObserver)
        XCTAssertFalse(redirect.tryWindowEscapeHandler)
        XCTAssertTrue(redirect.monitorKeys)
        XCTAssertEqual(redirect.monitorPresses, true)
        let noWindow = loom_modal_events(false, false, false, false, false)
        XCTAssertFalse(noWindow.installWindowCloseObserver)
        XCTAssertFalse(noWindow.tryWindowEscapeHandler)
        XCTAssertTrue(noWindow.monitorKeys)
        XCTAssertEqual(noWindow.monitorPresses, false)
    }

    func testCloseRules() {
        XCTAssertTrue(loom_modal_visibility(false, false, false, false).canClose)
        XCTAssertFalse(loom_modal_visibility(false, true, false, false).canClose)
        XCTAssertTrue(loom_modal_visibility(false, false, false, true).tryMorph)
        XCTAssertFalse(loom_modal_visibility(false, false, false, false).tryMorph)
        XCTAssertTrue(loom_modal_delays_close(0.2))
        XCTAssertFalse(loom_modal_delays_close(0))
    }
}
