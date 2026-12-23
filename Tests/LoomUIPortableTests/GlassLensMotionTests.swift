import LoomCore
@testable import LoomUI
import XCTest

final class GlassLensMotionTests: XCTestCase {
    func testLiveMotionWaitsForItsFrameEvenWithATimerTick() {
        var grid = MetalGlassSegmentedLens.FrameGrid(origin: 0, period: 0.01)
        grid.noteFrame(target: 0.01, timestamp: 0)
        let receipt = 0.012
        let target = grid.target(after: receipt, frames: 0)
        XCTAssertNil(GlassLensMotion.startTime(receipt: receipt, replaying: false, grid: grid, timerTime: 9))
        grid.noteFrame(target: target, timestamp: target - grid.period)
        XCTAssertEqual(GlassLensMotion.startTime(receipt: receipt, replaying: false, grid: grid, timerTime: 9), target)
    }

    func testReplayUsesTheReceiptAndTimerWaitsForItsFirstTick() {
        let grid = MetalGlassSegmentedLens.FrameGrid(origin: 0, period: 0.01)
        XCTAssertEqual(GlassLensMotion.startTime(receipt: 1, replaying: true, grid: grid, timerTime: 3), 1)
        XCTAssertNil(GlassLensMotion.startTime(receipt: 1, replaying: false, grid: nil, timerTime: nil))
        XCTAssertEqual(GlassLensMotion.startTime(receipt: 1, replaying: false, grid: nil, timerTime: 3), 3)
    }

    func testMovingByMoreThanAPointOverridesLiftAndDrop() {
        XCTAssertEqual(GlassLensMotion.spring(centerDelta: 1, from: 0, to: 1), .lift)
        XCTAssertEqual(GlassLensMotion.spring(centerDelta: -1, from: 1, to: 0), .drop)
        XCTAssertEqual(GlassLensMotion.spring(centerDelta: 1.01, from: 0, to: 1), .move)
        XCTAssertEqual(GlassLensMotion.spring(centerDelta: -1.01, from: 1, to: 0), .move)
        XCTAssertEqual(GlassLensMotion.spring(centerDelta: 0, from: 0.5, to: 0.5), .move)
    }

    private typealias Grid = MetalGlassSegmentedLens.FrameGrid

    private let rest = CGRect(x: 10, y: 4, width: 40, height: 20), lifted = CGRect(x: 2, y: -4, width: 56, height: 36)

    private func numbers(_ frame: CGRect) -> [Double] { [frame.minX, frame.minY, frame.width, frame.height].map { Double($0) } }

    private func assert(_ springs: LoomGlassLensSprings, follow expected: [MetalGlassSpringValue], from start: Double, line: UInt = #line) {
        for time in stride(from: start, to: start + 1, by: 0.013) {
            let shown = numbers(springs.frame(at: time, grid: nil)) + [springs.progress(at: time, grid: nil)]
            var values = expected.map { $0.value(at: time) }
            values[2] = max(0, values[2])
            values[3] = max(0, values[3])
            values[4] = min(1, max(0, values[4]))
            for (a, b) in zip(shown, values) { XCTAssertEqual(a, b, accuracy: 1e-9, line: line) }
            XCTAssertEqual(springs.isSettled(at: time), expected.allSatisfy { $0.isSettled(at: time) }, line: line)
        }
    }

    func testAPlacedLensRestsAtOnce() {
        var springs = LoomGlassLensSprings()
        XCTAssertFalse(springs.isPlaced)
        springs.move(to: lifted, progress: 1, receipt: 0)
        springs.place(rest, progress: 0.5)
        XCTAssertTrue(springs.isPlaced)
        XCTAssertTrue(springs.isSettled(at: 0), "a placed lens drops what was waiting")
        XCTAssertEqual(springs.frame(at: 3, grid: nil), rest)
        XCTAssertEqual(springs.progress(at: 3, grid: nil), 0.5)
        springs.remove()
        XCTAssertFalse(springs.isPlaced)
    }

    func testEveryPartFollowsTheSpringOfTheMove() {
        let moved = lifted.offsetBy(dx: 60, dy: 0)
        for (goal, progress, spring) in [(lifted, 1.0, MetalGlassSpring.lift), (moved, 1, .move)] {
            var springs = LoomGlassLensSprings()
            springs.place(rest, progress: 0)
            var expected = (numbers(rest) + [0]).map { MetalGlassSpringValue($0) }
            springs.move(to: goal, progress: progress, receipt: 5)
            springs.startQueued(replaying: true, grid: nil, timerTime: nil)
            for (i, value) in (numbers(goal) + [progress]).enumerated() { expected[i].retarget(value, spring: spring, at: 5, quantum: MetalGlassPress.clockStep) }
            assert(springs, follow: expected, from: 5)
            springs.move(to: goal.insetBy(dx: 8, dy: 8), progress: 0, receipt: 5.1)
            springs.startQueued(replaying: true, grid: nil, timerTime: nil)
            let center = expected[0].value(at: 5.1) + expected[2].value(at: 5.1) / 2
            let next = GlassLensMotion.spring(centerDelta: center - Double(goal.midX), from: 1, to: 0)
            for (i, value) in (numbers(goal.insetBy(dx: 8, dy: 8)) + [0]).enumerated() { expected[i].retarget(value, spring: next, at: 5.1, quantum: MetalGlassPress.clockStep) }
            assert(springs, follow: expected, from: 5.1)
        }
    }

    func testMovesWaitInOrderForTheirFrames() {
        var grid = Grid(origin: 0, period: 0.01)
        grid.noteFrame(target: 0.01, timestamp: 0)
        var springs = LoomGlassLensSprings()
        springs.place(rest, progress: 0)
        springs.move(to: lifted, progress: 1, receipt: 0.012)
        springs.move(to: rest, progress: 0, receipt: 0.032)
        springs.startQueued(replaying: false, grid: grid, timerTime: 9)
        XCTAssertFalse(springs.isSettled(at: 9))
        XCTAssertEqual(springs.frame(at: 9, grid: nil), rest, "nothing starts before its frame")
        let first = grid.target(after: 0.012, frames: 0)
        grid.noteFrame(target: first, timestamp: first - grid.period)
        springs.startQueued(replaying: false, grid: grid, timerTime: 9)
        XCTAssertEqual(springs.frame(at: 9, grid: nil), lifted)
        XCTAssertFalse(springs.isSettled(at: 9), "the second move is still waiting")
        let second = grid.target(after: 0.032, frames: 0)
        grid.noteFrame(target: second, timestamp: second - grid.period)
        springs.startQueued(replaying: false, grid: grid, timerTime: 9)
        XCTAssertEqual(springs.frame(at: 9, grid: nil), rest)
        XCTAssertTrue(springs.isSettled(at: 9))
    }

    func testWithoutAGridMovesWaitForTheTimer() {
        var springs = LoomGlassLensSprings()
        springs.place(rest, progress: 0)
        springs.move(to: lifted, progress: 1, receipt: 1)
        springs.startQueued(replaying: false, grid: nil, timerTime: nil)
        XCTAssertFalse(springs.isSettled(at: 20))
        springs.startQueued(replaying: false, grid: nil, timerTime: 3)
        XCTAssertEqual(springs.frame(at: 3, grid: nil).minX, rest.minX, accuracy: 0.5)
        XCTAssertTrue(springs.isSettled(at: 20))
    }
}
