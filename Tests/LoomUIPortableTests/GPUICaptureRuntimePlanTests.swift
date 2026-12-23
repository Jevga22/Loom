import XCTest
import LoomGeometry
@testable import LoomUI

final class GPUICaptureRuntimePlanTests: XCTestCase {
    func testHeadlessCaptureDefaults() {
        XCTAssertEqual(LoomGPUICaptureRuntimePlan.defaultScale, 2)
        XCTAssertEqual(LoomGPUICaptureRuntimePlan.defaultFrame, CGRect(x: 0, y: 0, width: 1080, height: 800))
        XCTAssertEqual(LoomGPUICaptureRuntimePlan.defaultBenchRate, 60)
        XCTAssertEqual(LoomGPUICaptureRuntimePlan.headlessEnvKey, "LOOM_HEADLESS")
        XCTAssertEqual(LoomGPUICaptureRuntimePlan.dumpEnvKey, "LOOM_GPUI_DUMP")
        XCTAssertTrue(LoomGPUICaptureRuntimePlan.isHeadlessEnabled("1"))
        XCTAssertFalse(LoomGPUICaptureRuntimePlan.isHeadlessEnabled("0"))
        XCTAssertFalse(LoomGPUICaptureRuntimePlan.isHeadlessEnabled(nil))
    }
}
