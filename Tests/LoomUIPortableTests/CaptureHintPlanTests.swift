import Foundation
import XCTest
import LoomCore

final class CaptureHintPlanTests: XCTestCase {
    func testTheHintIsCenteredUnderTheTopEdgeWithItsTextInTheMiddle() {
        let plan = LoomCaptureHintPlan(text: CGSize(width: 99.2, height: 14.1), width: 301, top: 40)
        XCTAssertEqual(plan.frame, CGRect(x: 88, y: 50, width: 124, height: 25))
        XCTAssertEqual(plan.label, CGRect(x: 12, y: 5, width: 100, height: 15))
    }

    func testALongHintStaysInsideTheViewAndKeepsTheMiddleOfItsText() {
        let plan = LoomCaptureHintPlan(text: CGSize(width: 100, height: 15), width: 60, top: 0)
        XCTAssertEqual(plan.frame, CGRect(x: 8, y: 10, width: 44, height: 25))
        XCTAssertEqual(plan.label, CGRect(x: -28, y: 5, width: 100, height: 15))
    }

    func testTheNoticeFadesInWaitsAndFadesOut() {
        XCTAssertEqual([0, 0.075, 0.15, 2.5].map(LoomCaptureHintPlan.opacity), [0, 0.5, 1, 1])
        XCTAssertEqual(LoomCaptureHintPlan.opacity(after: 2.65), 0.5, accuracy: 0.001)
        XCTAssertEqual(LoomCaptureHintPlan.opacity(after: 9), 0)
    }
}
