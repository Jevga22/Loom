import LoomCore
import XCTest
@testable import LoomUI

final class AlphaMorphologyPlanTests: XCTestCase {
    func testTrustCapsAndSignedRadius() throws {
        let limit = AlphaMorphologyPlan.limit(blur: 100, trust: .untrusted)
        XCTAssertEqual(limit, 8)
        XCTAssertEqual(AlphaMorphologyPlan.limit(blur: 100, trust: .app), 64)
        XCTAssertEqual(AlphaMorphologyPlan.limit(blur: 4, trust: .user), 4)
        let plan = try XCTUnwrap(AlphaMorphologyPlan(value: .record(["radius": .int(-90), "blur": .int(90)]), limit: limit))
        XCTAssertEqual(plan.radius, -8)
        XCTAssertEqual(plan.blur, 8)
        XCTAssertNil(plan.threshold)
        XCTAssertEqual(plan.tintMatrix(alpha: 0.75).gain, 0.75)
        XCTAssertNil(AlphaMorphologyPlan(value: .null, limit: limit))
    }

    func testThresholdRampAndInvertedTint() throws {
        let plan = try XCTUnwrap(AlphaMorphologyPlan(value: .record([
            "threshold": .double(0.25), "softness": .double(0.5), "invert": .bool(true)
        ]), limit: 8))
        let ramp = try XCTUnwrap(plan.threshold)
        XCTAssertEqual(ramp.gain, 2)
        XCTAssertEqual(ramp.bias, 0)
        let tint = plan.tintMatrix(alpha: 0.75)
        XCTAssertEqual(tint.gain, -0.75)
        XCTAssertEqual(tint.bias, 0.75)
    }

    func testNonFiniteThresholdAndMinimumSoftness() throws {
        let plan = try XCTUnwrap(AlphaMorphologyPlan(value: .record([
            "threshold": .double(.nan), "softness": .int(0), "radius": .double(.infinity)
        ]), limit: 8))
        XCTAssertEqual(plan.radius, 0)
        let ramp = try XCTUnwrap(plan.threshold)
        XCTAssertEqual(ramp.gain, 255, accuracy: 0.0001)
        XCTAssertEqual(ramp.bias, -127, accuracy: 0.0001)
    }
}
