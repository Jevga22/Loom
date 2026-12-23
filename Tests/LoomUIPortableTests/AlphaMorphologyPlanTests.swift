import Foundation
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

    func testFilterChainKeepsSignedRadiusAndAppliesTintAfterTheClamp() throws {
        let plan = try XCTUnwrap(AlphaMorphologyPlan(value: .record([
            "radius": .int(-3), "blur": .int(4), "threshold": .double(0.25), "softness": .double(0.5), "invert": .bool(true)
        ]), limit: 8))
        let stages = try XCTUnwrap(plan.filters(tint: { [-0.25, 0.5, 1.25, 0.75] }, make: { $0 }))
        XCTAssertEqual(stages, [
            .morphology(-3), .blur(4), .matrix(gain: 2, bias: 0, red: 0, green: 0, blue: 0),
            .clamp, .matrix(gain: -0.75, bias: 0.75, red: -0.25, green: 0.5, blue: 1.25)
        ])
    }

    func testZeroRadiusAndBlurOnlyNeedTheTint() throws {
        let plan = try XCTUnwrap(AlphaMorphologyPlan(value: .record([:]), limit: 8))
        XCTAssertEqual(plan.filters(tint: { [1, 0, 0, 0.5] }, make: { $0 }),
                       [.matrix(gain: 0.5, bias: 0, red: 1, green: 0, blue: 0)])
        for components: [CGFloat]? in [nil, [], [1, 0, 0], [1, 0, 0, 0, 1]] {
            let filters = plan.filters(tint: { components }) { stage in
                XCTFail("Unexpected filter for an invalid tint")
                return stage
            }
            XCTAssertNil(filters)
        }
    }

    func testUnavailableFilterStopsTheChainImmediately() throws {
        let plan = try XCTUnwrap(AlphaMorphologyPlan(value: .record([
            "radius": .int(2), "blur": .int(1), "threshold": .double(0.5)
        ]), limit: 8))
        for failure in 1...5 {
            var attempts = 0
            var conversions = 0
            let filters: [AlphaMorphologyPlan.Stage]? = plan.filters(tint: {
                conversions += 1
                return [1, 1, 1, 1]
            }) { stage in
                attempts += 1
                return attempts == failure ? nil : stage
            }
            XCTAssertNil(filters)
            XCTAssertEqual(attempts, failure)
            XCTAssertEqual(conversions, failure == 5 ? 1 : 0)
        }
    }
}
