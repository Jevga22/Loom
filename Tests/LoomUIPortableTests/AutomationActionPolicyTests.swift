import XCTest
@testable import LoomUI

final class AutomationActionPolicyTests: XCTestCase {
    func testAllMoveDecisions() {
        XCTAssertEqual(AutomationActionPolicy.moveDecision(reordering: true, busy: false, hasRow: true, from: 0, range: 0...2, index: 1), .failure("a drag is in progress"))
        XCTAssertEqual(AutomationActionPolicy.moveDecision(reordering: false, busy: true, hasRow: true, from: 0, range: 0...2, index: 1), .failure("it is busy"))
        XCTAssertEqual(AutomationActionPolicy.moveDecision(reordering: false, busy: false, hasRow: false, from: nil, range: nil, index: 1), .failure("neither it nor a row around it is in a loop with .onMove { … }"))
        XCTAssertEqual(AutomationActionPolicy.moveDecision(reordering: false, busy: false, hasRow: true, from: nil, range: nil, index: 1), .failure("its row is not realised; scroll(…) to it first"))
        XCTAssertEqual(AutomationActionPolicy.moveDecision(reordering: false, busy: false, hasRow: true, from: 0, range: nil, index: 1), .failure("its row cannot move (.moveDisabled)"))
        XCTAssertEqual(AutomationActionPolicy.moveDecision(reordering: false, busy: false, hasRow: true, from: 0, range: 0...1, index: 2), .failure("index 2 is outside 0…1, where its row can move"))
        XCTAssertEqual(AutomationActionPolicy.moveDecision(reordering: false, busy: false, hasRow: true, from: 1, range: 0...2, index: 1), .noChange)
        XCTAssertEqual(AutomationActionPolicy.moveDecision(reordering: false, busy: false, hasRow: true, from: 0, range: 0...2, index: 1), .proceed)
    }

    func testTypeSelectPinAndPointer() {
        XCTAssertTrue(AutomationActionPolicy.canType(visible: true, disabled: false, isTextField: true, hasBindingOrChange: true))
        XCTAssertFalse(AutomationActionPolicy.canType(visible: false, disabled: false, isTextField: true, hasBindingOrChange: true))
        XCTAssertFalse(AutomationActionPolicy.canType(visible: true, disabled: true, isTextField: true, hasBindingOrChange: true))
        XCTAssertFalse(AutomationActionPolicy.canType(visible: true, disabled: false, isTextField: false, hasBindingOrChange: true))
        XCTAssertFalse(AutomationActionPolicy.canType(visible: true, disabled: false, isTextField: true, hasBindingOrChange: false))
        XCTAssertTrue(AutomationActionPolicy.canSelect(isSegments: true, disabled: false, busy: false))
        XCTAssertFalse(AutomationActionPolicy.canSelect(isSegments: false, disabled: false, busy: false))
        XCTAssertFalse(AutomationActionPolicy.canSelect(isSegments: true, disabled: true, busy: false))
        XCTAssertFalse(AutomationActionPolicy.canSelect(isSegments: true, disabled: false, busy: true))
        XCTAssertEqual(AutomationActionPolicy.pinShift([1, 2, 3]), 6)
        XCTAssertEqual(AutomationActionPolicy.pointerPoint(x: 2, y: 3, bounds: CGSize(width: 20, height: 10), control: CGSize(width: 8, height: 4)), CGPoint(x: 8, y: 6))
        XCTAssertEqual(AutomationActionPolicy.pointerPhase(0), .press)
        XCTAssertEqual(AutomationActionPolicy.pointerPhase(1), .drag)
        XCTAssertEqual(AutomationActionPolicy.pointerPhase(3), .hover)
        XCTAssertEqual(AutomationActionPolicy.pointerPhase(4), .endHover)
        XCTAssertEqual(AutomationActionPolicy.pointerPhase(2), .release)
    }

    func testMetalGlassStatsAggregatesBothWatchingStates() {
        let off = AutomationActionPolicy.metalGlassStats(groupCount: 2, sharedCount: 1, controlCount: 3, captureSeconds: [0.5], gpuSeconds: [0.25, 0.75], copiedLayers: [2, 4], passes: 5, watching: false, busy: false, idleFrames: 7)
        XCTAssertEqual(off["watching"], 0)
        XCTAssertEqual(off["busy"], 0)
        XCTAssertEqual(off["groups"], 2)
        XCTAssertEqual(off["shared"], 1)
        XCTAssertEqual(off["controls"], 3)
        XCTAssertEqual(off["captureSeconds"], 0.5)
        XCTAssertEqual(off["gpuSeconds"], 1)
        XCTAssertEqual(off["copiedLayers"], 6)
        XCTAssertEqual(off["passes"], 5)
        XCTAssertEqual(off["idleFrames"], 7)
        let on = AutomationActionPolicy.metalGlassStats(groupCount: 0, sharedCount: 0, controlCount: 0, captureSeconds: [], gpuSeconds: [], copiedLayers: [], passes: 0, watching: true, busy: true, idleFrames: 0)
        XCTAssertEqual(on["watching"], 1)
        XCTAssertEqual(on["busy"], 1)
    }
}
