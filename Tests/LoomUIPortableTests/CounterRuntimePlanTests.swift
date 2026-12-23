import XCTest
@testable import LoomUI

final class CounterRuntimePlanTests: XCTestCase {
    func testDigitAndMetricRules() {
        XCTAssertTrue(LoomCounterRuntimePlan.shouldForceDigits(monospaced: nil))
        XCTAssertTrue(LoomCounterRuntimePlan.shouldForceDigits(monospaced: false))
        XCTAssertFalse(LoomCounterRuntimePlan.shouldForceDigits(monospaced: true))
        XCTAssertEqual(LoomCounterRuntimePlan.midpointY(baseline: 14, capHeight: 10), 9)
        XCTAssertEqual(LoomCounterRuntimePlan.morphHeight(ascender: 12, descender: -4), 16)
        XCTAssertTrue(LoomCounterRuntimePlan.canReuseDigitSwap(previousBoxCount: 3, previousOffsetCount: 3, nextSegmentCount: 3))
        XCTAssertFalse(LoomCounterRuntimePlan.canReuseDigitSwap(previousBoxCount: 2, previousOffsetCount: 3, nextSegmentCount: 3))
        XCTAssertEqual(LoomCounterRuntimePlan.rtlAdvance(left: 5, width: 12), 22)
    }
}
