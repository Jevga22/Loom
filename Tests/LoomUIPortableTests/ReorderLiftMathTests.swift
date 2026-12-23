import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class ReorderLiftMathTests: XCTestCase {
    func testDisplacementAndShiftedOrigin() {
        let offset = ReorderLiftMath.displacement(from: CGPoint(x: 40, y: 120), to: CGPoint(x: 15, y: 90))
        XCTAssertEqual(offset, CGPoint(x: 25, y: 30))
        XCTAssertEqual(ReorderLiftMath.shiftedOrigin(CGPoint(x: 100, y: 200), by: offset), CGPoint(x: 75, y: 170))
    }

    func testSlideCurveSelectsStripWhenHolding() {
        XCTAssertEqual(ReorderLiftMath.slideCurve(hold: true), .strip)
        XCTAssertEqual(ReorderLiftMath.slideCurve(hold: true).duration, 0.2)
        XCTAssertEqual(ReorderLiftMath.slideCurve(hold: true).timingName, "easeOut")
        XCTAssertEqual(ReorderLiftMath.slideCurve(hold: false), .row)
        XCTAssertEqual(ReorderLiftMath.slideCurve(hold: false).duration, 0.25)
        XCTAssertEqual(ReorderLiftMath.slideCurve(hold: false).timingName, "default")
    }

    func testNonReorderableControlsMatchInteractiveInputs() {
        XCTAssertTrue(ReorderLiftMath.isNonReorderableControl(.toggle))
        XCTAssertTrue(ReorderLiftMath.isNonReorderableControl(.slider))
        XCTAssertTrue(ReorderLiftMath.isNonReorderableControl(.stepSlider))
        XCTAssertTrue(ReorderLiftMath.isNonReorderableControl(.textField))
        XCTAssertFalse(ReorderLiftMath.isNonReorderableControl(.hstack))
        XCTAssertFalse(ReorderLiftMath.isNonReorderableControl(.text))
        XCTAssertFalse(ReorderLiftMath.isNonReorderableControl(.button))
    }

    func testUnionSlotRectReturnsNilForEmptyAndCoversAllFrames() {
        XCTAssertNil(ReorderLiftMath.unionSlotRect([]))
        let union = ReorderLiftMath.unionSlotRect([
            CGRect(x: 10, y: 20, width: 30, height: 10),
            CGRect(x: 25, y: 5, width: 40, height: 50)
        ])
        XCTAssertEqual(union, CGRect(x: 10, y: 5, width: 55, height: 50))
    }
}
