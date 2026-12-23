import XCTest
@testable import LoomUI

final class GPUIFrameLogPlanTests: XCTestCase {
    func testIntervalMetricsAndPerFrameMath() {
        XCTAssertFalse(LoomGPUIFrameLogPlan.shouldFlush(frameCount: 239))
        XCTAssertTrue(LoomGPUIFrameLogPlan.shouldFlush(frameCount: 240))
        XCTAssertTrue(LoomGPUIFrameLogPlan.hasRendererMetrics(count: 11))
        XCTAssertFalse(LoomGPUIFrameLogPlan.hasRendererMetrics(count: 10))
        XCTAssertEqual(LoomGPUIFrameLogPlan.resolvedPastMetrics([1, 2], currentCount: 3), [0, 0, 0])
        XCTAssertEqual(LoomGPUIFrameLogPlan.resolvedPastMetrics([1, 2, 3], currentCount: 3), [1, 2, 3])
        XCTAssertEqual(LoomGPUIFrameLogPlan.millisecondsPerFrame(0.24), 1.0, accuracy: 1e-9)
        XCTAssertEqual(LoomGPUIFrameLogPlan.deltaPerFrame(current: 480, previous: 240), 1.0, accuracy: 1e-9)
        XCTAssertEqual(LoomGPUIFrameLogPlan.averagePerFrame(720), 3)
    }
}
