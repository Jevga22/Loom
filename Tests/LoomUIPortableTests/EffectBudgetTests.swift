import XCTest
@testable import LoomUI

final class EffectBudgetTests: XCTestCase {
    func testDerivedFrameAndStepBudgets() {
        let plugin = LoomEffectBudget.plugin
        XCTAssertEqual(plugin.runFrames, 122)
        XCTAssertEqual(plugin.runSteps, 240)
        XCTAssertEqual(plugin.runMilliseconds, 480, accuracy: 1e-9)

        let game = LoomEffectBudget.pluginGame
        XCTAssertEqual(game.continuous, .plugin)
        XCTAssertEqual(game.bodies, LoomContinuousBudget.plugin.bodies)
        XCTAssertEqual(LoomContinuousBudget.plugin.bodies, 320)
    }

    func testUserActionGateCreditsAndRefresh() {
        var gate = LoomUserActionGate(runsPerAction: 2)
        XCTAssertTrue(gate.isFresh(1))
        XCTAssertTrue(gate.take(1))
        XCTAssertFalse(gate.isFresh(1))
        XCTAssertTrue(gate.take(1))
        XCTAssertFalse(gate.take(1))
        XCTAssertEqual(gate.granted, 2)
        XCTAssertEqual(gate.refused, 1)

        XCTAssertTrue(gate.isFresh(2))
        XCTAssertTrue(gate.take(2))
        XCTAssertEqual(gate.credits, 1)
        XCTAssertEqual(gate.granted, 3)
    }
}
