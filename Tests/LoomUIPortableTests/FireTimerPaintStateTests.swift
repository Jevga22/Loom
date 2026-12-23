import LoomCore
@testable import LoomUI
import XCTest

final class FireTimerPaintStateTests: XCTestCase {
    func testEmitterWaitsForMotionAndStopsAtExpiry() {
        for remaining in [0.0, -1, .nan, 100] {
            let plan = FireTimerPlayback(remaining: remaining, timeout: 100, counting: true, visible: true, paused: false, hasEmitter: false)
            XCTAssertNil(plan.emitter)
            XCTAssertFalse(plan.moving)
        }
        let stopped = FireTimerPlayback(remaining: 0, timeout: 100, counting: true, visible: true, paused: false, hasEmitter: true)
        XCTAssertNil(stopped.emitter)
        let infinite = FireTimerPlayback(remaining: .infinity, timeout: 100, counting: false, visible: true, paused: false, hasEmitter: true)
        XCTAssertNil(infinite.emitter)
    }

    func testEmitterPauseAndVisibilityPreserveTheHead() throws {
        func playback(visible: Bool, paused: Bool) -> FireTimerPlayback {
            FireTimerPlayback(remaining: 30, timeout: 60, counting: true, visible: visible, paused: paused, hasEmitter: true)
        }
        let paused = playback(visible: true, paused: true)
        XCTAssertTrue(paused.active)
        XCTAssertFalse(paused.running)
        let frozen = try XCTUnwrap(paused.emitter)
        XCTAssertTrue(frozen.paused)
        XCTAssertNil(frozen.duration)
        let hidden = playback(visible: false, paused: false)
        XCTAssertFalse(hidden.active)
        XCTAssertNil(hidden.emitter?.duration)
        let resumed = try XCTUnwrap(playback(visible: true, paused: false).emitter)
        XCTAssertEqual(resumed.angle, .pi / 2, accuracy: 1e-9)
        XCTAssertEqual(resumed.angle, frozen.angle)
        XCTAssertEqual(resumed.duration, 30)
    }

    private typealias State = FireTimerPaintState<[CGFloat]>

    private let red: [CGFloat] = [1, 0, 0, 1]
    private let blue: [CGFloat] = [0, 0, 1, 1]

    private func painted(_ share: CGFloat = 0.5) -> State {
        var state = State(same: FireTimerTiming.sameShade)
        XCTAssertEqual(state.run(share: share, color: red, keepsShape: true, keepsSpace: true, running: true, live: true), .draw(shared: false))
        draw(&state, share, red)
        return state
    }

    private func draw(_ state: inout State, _ share: CGFloat, _ color: [CGFloat], file: StaticString = #filePath, line: UInt = #line) {
        guard let change = state.change(share: share, color: color, generation: state.generation) else { return XCTFail("nothing to draw", file: file, line: line) }
        XCTAssertTrue(state.commit(change, share: share, color: color, generation: state.generation), file: file, line: line)
    }

    private func run(_ state: inout State, _ share: CGFloat, _ color: [CGFloat], shape: Bool = true, space: Bool = true, running: Bool = true, live: Bool = true) -> FireTimerPaintStep {
        state.run(share: share, color: color, keepsShape: shape, keepsSpace: space, running: running, live: live)
    }

    func testTheFirstRingIsDrawnAtOnceAndSharedWhileTheTimerRests() {
        for live in [true, false] {
            var resting = State(same: FireTimerTiming.sameShade), running = resting
            XCTAssertEqual(run(&resting, 0.5, red, running: false, live: live), .draw(shared: true))
            XCTAssertEqual(run(&running, 0.5, red, running: true, live: live), .draw(shared: false))
        }
    }

    func testAnUnchangedRingIsLeftAlone() {
        var state = painted()
        XCTAssertEqual(run(&state, 0.5, red), .none)
        XCTAssertEqual(run(&state, 0.5, [0.999, 0.001, 0, 1]), .none)
        XCTAssertNil(state.change(share: 0.5, color: red, generation: state.generation))
        XCTAssertEqual(state.draws, 1)
    }

    func testAChangedRingWaitsForTheNextFlushOnlyWhileItIsVisible() {
        for (share, color) in [(CGFloat(0.4), red), (0.5, blue)] {
            var visible = painted(), hidden = painted()
            XCTAssertEqual(run(&visible, share, color), .queue)
            XCTAssertEqual(run(&hidden, share, color, live: false), .draw(shared: false))
        }
    }

    func testANewShapeIsDrawnAtOnceAndANewColorSpaceOnlyRecolors() {
        var state = painted()
        XCTAssertEqual(run(&state, 0.5, red, space: false), .queue)
        XCTAssertEqual(state.change(share: 0.5, color: red, generation: state.generation), FireTimerPaintChange(shape: false, color: true))
        draw(&state, 0.5, red)
        XCTAssertEqual(state.draws, 1)
        XCTAssertEqual(run(&state, 0.5, red, shape: false, running: false), .draw(shared: true))
        let nearlyRed: [CGFloat] = [0.999, 0.001, 0, 1]
        XCTAssertEqual(state.change(share: 0.5, color: nearlyRed, generation: state.generation), FireTimerPaintChange(shape: true, color: false))
        draw(&state, 0.5, nearlyRed)
        XCTAssertEqual(state.color, red)
        XCTAssertEqual(state.draws, 2)
    }

    func testRetimingKeepsTheRingAndRepaintsOnlyAnotherColor() {
        var state = painted()
        XCTAssertFalse(state.retime(color: red))
        XCTAssertTrue(state.retime(color: blue))
        XCTAssertEqual(state.share, 0.5)
        XCTAssertEqual(state.color, red)
    }

    func testOlderRequestsAreDroppedAfterEveryNewPlan() {
        let plans: [(inout State) -> Void] = [
            { _ = $0.run(share: 0.5, color: [1, 0, 0, 1], keepsShape: true, keepsSpace: true, running: true, live: true) },
            { _ = $0.retime(color: [1, 0, 0, 1]) },
            { $0.stop() },
        ]
        for plan in plans {
            var state = painted()
            let old = state.generation, change = FireTimerPaintChange(shape: true, color: true)
            plan(&state)
            XCTAssertNil(state.change(share: 0.1, color: blue, generation: old))
            XCTAssertFalse(state.commit(change, share: 0.1, color: blue, generation: old))
            XCTAssertNotEqual(state.share, 0.1)
            XCTAssertNotEqual(state.color, blue)
            XCTAssertEqual(state.draws, 1)
        }
    }

    func testOnlyAnEarlierWakeReplacesTheTimer() {
        var state = painted()
        XCTAssertTrue(state.arm(at: 10))
        XCTAssertFalse(state.arm(at: 10))
        XCTAssertFalse(state.arm(at: 12))
        XCTAssertEqual(state.wakesAt, 10)
        XCTAssertTrue(state.arm(at: 8))
        XCTAssertEqual(state.wakesAt, 8)
        state.disarm()
        XCTAssertFalse(state.isArmed)
        XCTAssertTrue(state.arm(at: 20))
    }

    func testAWakeFiresOnceForTheCurrentPlan() {
        var state = painted()
        XCTAssertNil(state.fire())
        XCTAssertTrue(state.arm(at: 1))
        XCTAssertEqual(state.fire(), state.generation)
        XCTAssertFalse(state.isArmed)
        XCTAssertNil(state.fire())
    }

    func testStoppingForgetsTheRingAndTheWake() {
        var state = painted()
        XCTAssertTrue(state.arm(at: 1))
        state.stop()
        XCTAssertNil(state.share)
        XCTAssertNil(state.color)
        XCTAssertFalse(state.isArmed)
        XCTAssertEqual(run(&state, 0.5, red), .draw(shared: false))
    }

    func testTheRingHoldsForTheFirstHundredthOfTheTimeout() {
        XCTAssertTrue(FireTimerTiming.holds(10, timeout: 10))
        XCTAssertTrue(FireTimerTiming.holds(9.92, timeout: 10))
        XCTAssertFalse(FireTimerTiming.holds(9.905, timeout: 10))
        XCTAssertFalse(FireTimerTiming.holds(5, timeout: 10))
        XCTAssertTrue(FireTimerTiming.holdEnds(from: 10, to: 9.9, timeout: 10))
        XCTAssertFalse(FireTimerTiming.holdEnds(from: 10, to: 9.95, timeout: 10))
        XCTAssertFalse(FireTimerTiming.holdEnds(from: 9.9, to: 9.8, timeout: 10))
    }

    func testShadesAreComparedInEightBitSteps() {
        XCTAssertTrue(FireTimerTiming.sameShade([0.5, 0.2], [0.5005, 0.2]))
        XCTAssertFalse(FireTimerTiming.sameShade([0.5, 0.2], [0.51, 0.2]))
        XCTAssertFalse(FireTimerTiming.sameShade([0.5, 0.2], [0.5, 0.21]))
    }
}
