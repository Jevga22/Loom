import LoomCore
@testable import LoomUI
import XCTest

final class PieChartPresentationPolicyTests: XCTestCase {
    func testFinalTickAndRetarget() {
        let tick = PieChartTickPolicy(countsChanged: true, isCounting: false, frame: 2, shownHoverFrame: 1, hoverFrameCount: 3)
        XCTAssertTrue(tick.shouldLayout(isOnScreen: false))
        XCTAssertEqual(tick.hoverAction(hasHoverPoint: false, idChanged: true), .none)
        XCTAssertEqual(tick.hoverAction(hasHoverPoint: true, idChanged: true), .rehover)
        XCTAssertEqual(tick.hoverAction(hasHoverPoint: true, idChanged: false), .repositionTooltip)
        XCTAssertFalse(PieChartTickPolicy.shouldStopTicking(isDone: tick.done, shownHoverFrame: 0, hoverFrameCount: 4))
        XCTAssertTrue(PieChartTickPolicy.shouldStopTicking(isDone: tick.done, shownHoverFrame: 2, hoverFrameCount: 3))
        typealias Hover = PieChartHoverPresentationPolicy
        XCTAssertTrue(Hover.shouldFinishImmediatelyOnRetarget(frameCount: 2, isOnScreen: false))
        XCTAssertFalse(Hover.shouldStartTickingOnRetarget(frameCount: 1))
        XCTAssertFalse(Hover.shouldRelayoutOnHoverChange(idChanged: true, isTicking: true))
        XCTAssertEqual(Hover.staleSectionIDs(existing: ["a", "b"], active: ["b"]), ["a"])
        let frames = Hover.projectHoverFrames(ids: ["a", "b"], selection: [0, 1, 0.5, -1], radius: [1, 0, 0, 0.25], count: 2)
        XCTAssertEqual(frames[0].selection, ["b": 1])
        XCTAssertEqual(frames[1], .init(selection: ["a": 0.5], radius: ["b": 0.25]))
    }

    func testParticleCycle() throws {
        let track = PieChartParticles.tracks[0]
        let frames = try XCTUnwrap(PieChartParticleKeyframes(track))
        XCTAssertEqual(frames.duration, track.total)
        XCTAssertEqual(frames.positions.first, frames.initial.position)
        XCTAssertEqual(frames.positionTimes.count, track.cycle.count * 2)
        XCTAssertEqual(frames.alphas, track.cycle.map { $0.alpha })
        XCTAssertEqual(frames.scales, track.cycle.map { $0.scale })
        XCTAssertEqual(frames.discreteTimes.count, track.cycle.count + 1)
        XCTAssertEqual(frames.discreteTimes.last, 1)
    }
}
