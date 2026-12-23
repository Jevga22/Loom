import LoomCoreAnimation
import XCTest

final class CubeTurnPlanTests: XCTestCase {
    func testDiscreteFramesSampleIntervalMidpointsInBothDirections() {
        let times = LoomCubeTurnPlan.keyTimes
        let forward = LoomCubeTurnPlan.frames(from: 0, to: 1) { $0 }
        let reverse = LoomCubeTurnPlan.frames(from: 1, to: 0) { $0 }
        XCTAssertEqual(forward.count, 60)
        XCTAssertEqual(times.count, forward.count + 1)
        XCTAssertEqual(times.first, 0)
        XCTAssertEqual(times.last, 1)
        for i in forward.indices {
            let time = (times[i] + times[i + 1]) / 2
            let expected = CGFloat(LoomResidualCurve.bezier(time, 0.42, 0, 0.58, 1))
            XCTAssertEqual(forward[i], expected, accuracy: 0.000001)
            XCTAssertEqual(reverse[i], 1 - expected, accuracy: 0.000001)
        }
    }
}
