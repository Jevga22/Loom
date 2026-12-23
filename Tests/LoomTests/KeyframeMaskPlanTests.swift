import LoomCore
import XCTest

final class KeyframeMaskPlanTests: XCTestCase {
    private let layer = CGRect(x: 0, y: 0, width: 100, height: 60)

    private func keyframes(_ values: [String: [Double]]) -> LoomKeyframes {
        LoomKeyframes(values: values, duration: 1, repeatCount: 0, autoreverse: false, delay: 0, timing: .named("linear"))
    }

    func testTheMaskRestsWhereItsLastFrameLeavesIt() {
        let plan = LoomKeyframeMaskPlan(keyframes(["maskWidth": [10, 40], "maskX": [-30, 5], "maskRadius": [0, 8]]), bounds: layer)
        XCTAssertEqual(plan.bounds, CGRect(x: 0, y: 0, width: 40, height: 60))
        XCTAssertEqual(plan.position, CGPoint(x: 55, y: 30))
        XCTAssertEqual(plan.radius, 8)
        XCTAssertEqual(plan.ring, 0)
        XCTAssertEqual(plan.tracks.map(\.name), ["maskWidth", "maskRadius", "maskX"])
        XCTAssertEqual(plan.tracks.map(\.path), ["bounds.size.width", "cornerRadius", "position.x"])
        XCTAssertEqual(plan.tracks.map(\.additive), [false, false, true])
        XCTAssertEqual(plan.tracks[2].values, [-35, 0])
    }

    func testAFlippedParentTurnsOnlyTheVerticalShift() {
        let k = keyframes(["maskX": [0, 4], "maskY": [0, 10]])
        let plan = LoomKeyframeMaskPlan(k, bounds: layer, ySign: -1)
        XCTAssertEqual(plan.position, CGPoint(x: 54, y: 20))
        XCTAssertEqual(plan.tracks.map(\.values), [[-4, 0], [10, 0]])
    }

    func testNegativeSizesCollapseInsteadOfTurningInsideOut() {
        let plan = LoomKeyframeMaskPlan(keyframes(["maskWidth": [20, -5], "maskRadius": [-3, -1]]), bounds: layer)
        XCTAssertEqual(plan.bounds.width, 0)
        XCTAssertEqual(plan.radius, 0)
        XCTAssertEqual(plan.tracks.map(\.values), [[20, 0], [0, 0]])
    }

    func testAnInvertedMaskGrowsARingThatCoversTheLayerAtItsFurthestShift() {
        var k = keyframes(["maskWidth": [10, 40], "maskRadius": [2, 8], "maskX": [-30, 0]])
        k.maskInverted = true
        let plan = LoomKeyframeMaskPlan(k, bounds: layer)
        XCTAssertTrue(plan.inverted)
        XCTAssertEqual(plan.ring, 220)
        XCTAssertEqual(plan.bounds.size, CGSize(width: 480, height: 500))
        XCTAssertEqual(plan.radius, 228)
        XCTAssertEqual(plan.tracks.map(\.values), [[450, 480], [222, 228], [-30, 0]])
    }

    func testTheCornerShapeFollowsTheMaskBeforeTheLayer() {
        var k = keyframes(["maskWidth": [1, 2]])
        XCTAssertEqual(LoomKeyframeMaskPlan(k, bounds: layer).corner, .inherited)
        k.maskCircular = true
        XCTAssertEqual(LoomKeyframeMaskPlan(k, bounds: layer).corner, .circular)
        k.maskContinuous = true
        XCTAssertEqual(LoomKeyframeMaskPlan(k, bounds: layer).corner, .continuous)
    }
}
