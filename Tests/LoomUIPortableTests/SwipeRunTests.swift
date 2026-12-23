import LoomCore
import XCTest

final class SwipeRunTests: XCTestCase {
    private func layout(_ count: Int = 3, direction: CGFloat = -1) -> LoomSwipeLayout {
        let buttons = (0..<count).map { _ in LoomSwipeLayout.Button(titleSize: CGSize(width: 30, height: 13), icon: .init(size: CGSize(width: 24, height: 24))) }
        let metrics = LoomSwipeMetrics.fitting(height: 70, buttons: buttons, pills: false, titleLineHeight: 14)
        return LoomSwipeLayout(metrics: metrics, buttons: buttons, direction: direction, size: CGSize(width: 400, height: 70), scale: 2)
    }

    private func run(_ layout: LoomSwipeLayout, time: Double = 10) -> LoomSwipeRun {
        var run = LoomSwipeRun(direction: layout.direction, time: time)
        run.configure(layout.parameters(isDestructive: false), animated: true)
        return run
    }

    private func opened(_ layout: LoomSwipeLayout) -> LoomSwipeRun {
        var run = run(layout)
        run.begin()
        let distance = CGFloat(run.motion.parameters.openDistance) * layout.direction
        _ = run.drag(to: distance, velocity: 0, sampledAt: 10, now: 10, reduceMotion: false)
        XCTAssertFalse(run.lift(at: distance, velocity: 0, sampledAt: 10, now: 10, cancelled: false, animated: true))
        run.catchUp(to: 15)
        return run
    }

    func testCatchingUpInPartsGivesTheSameMotionAsWholeFrames() {
        var whole = opened(layout()), parts = whole
        whole.close(at: 20, animated: true)
        parts.close(at: 20, animated: true)
        whole.catchUp(to: 20.1)
        for i in 1...7 { parts.catchUp(to: 20 + 0.1 * Double(i) / 7) }
        XCTAssertEqual(whole.motion.body.value, parts.motion.body.value, accuracy: 0.0001)
        XCTAssertGreaterThan(whole.motion.body.value, 1)
        XCTAssertLessThan(whole.motion.body.value, whole.motion.parameters.openDistance)
        XCTAssertEqual(whole.time, 20.1)
    }

    func testARestIsUsedOnlyAfterItsTimeAndOnlyOnce() {
        var run = opened(layout())
        let open = run.motion
        run.close(at: 20, animated: true)
        run.rest = LoomSwipeRun.Rest(motion: open, time: 21)
        var early = run
        early.catchUp(to: 20.1)
        XCTAssertLessThan(early.motion.body.value, open.body.value)
        XCTAssertNil(early.rest)
        run.catchUp(to: 21)
        XCTAssertEqual(run.motion.body.value, open.body.value)
        XCTAssertNil(run.rest)
    }

    func testAClosedRowEndsItsRunWhenTheDirectionTurns() {
        var closed = run(layout())
        XCTAssertEqual(closed.resume(toward: -30, at: 11), .continues)
        XCTAssertEqual(closed.resume(toward: 30, at: 11), .ended)
        var open = opened(layout())
        XCTAssertEqual(open.resume(toward: 30, at: 20), .continues)
    }

    func testAFillingOrWaitingRowRefusesANewSwipe() {
        var waiting = opened(layout()), filling = waiting
        waiting.awaitUpdate()
        XCTAssertEqual(waiting.resume(toward: -1, at: 20), .refused)
        waiting.close(at: 20, animated: false)
        XCTAssertFalse(waiting.awaitsUpdate)
        XCTAssertEqual(waiting.motion.state, .closed)
        filling.fill(400, at: 20, animated: true)
        XCTAssertEqual(filling.resume(toward: -1, at: 20.1), .refused)
        XCTAssertEqual(filling.motion.body.target, 474)
    }

    func testAFillStartsAtItsOwnTimeAndClosesWithoutSpeed() {
        var run = opened(layout())
        let before = run.motion.body.value
        run.fill(400, at: 60, animated: true)
        XCTAssertEqual(run.time, 60)
        run.catchUp(to: 60)
        XCTAssertEqual(run.motion.body.value, before)
        run.catchUp(to: 60.1)
        XCTAssertGreaterThan(run.motion.body.velocity, 0)
        run.close(at: 60.1, animated: true)
        XCTAssertEqual(run.motion.body.velocity, 0)
        XCTAssertEqual(run.motion.state, .settling(open: false))
    }

    func testADragReportsEachChangeOfTheArmedStateAndALiftCommits() {
        for direction in [CGFloat(-1), 1] {
            var run = run(layout(direction: direction))
            run.begin()
            let limit = CGFloat(run.motion.parameters.confirmationDistance) * direction
            XCTAssertFalse(run.drag(to: limit - 20 * direction, velocity: 0, sampledAt: 10, now: 10, reduceMotion: false))
            XCTAssertTrue(run.drag(to: limit + 20 * direction, velocity: 0, sampledAt: 10.01, now: 10.01, reduceMotion: false))
            XCTAssertFalse(run.drag(to: limit + 30 * direction, velocity: 0, sampledAt: 10.02, now: 10.02, reduceMotion: false))
            var cancelled = run
            XCTAssertFalse(cancelled.lift(at: limit + 30 * direction, velocity: 0, sampledAt: 10.02, now: 10.02, cancelled: true, animated: true))
            XCTAssertTrue(run.lift(at: limit + 30 * direction, velocity: 0, sampledAt: 10.02, now: 10.02, cancelled: false, animated: true))
            XCTAssertNil(run.samples.lastInterval)
        }
    }

    func testTheSampledSpeedDecidesALiftWithoutAGivenSpeed() {
        func lifts(by step: CGFloat) -> LoomSwipeMotion.State {
            var run = run(layout())
            run.begin()
            for i in 0...5 { _ = run.drag(to: CGFloat(i) * step, sampledAt: 10 + Double(i) * 0.01, now: 10, reduceMotion: false) }
            _ = run.lift(at: 5 * step, sampledAt: 10.05, now: 10, cancelled: false, animated: true)
            return run.motion.state
        }
        XCTAssertEqual(lifts(by: -4), .settling(open: true))
        XCTAssertEqual(lifts(by: -0.1), .settling(open: false))
    }

    func testNewOptionsMoveOnlyAnOpenRow() {
        let wide = layout(3).parameters(isDestructive: false)
        var open = opened(layout(1)), closed = run(layout(1))
        open.configure(wide, animated: false)
        XCTAssertEqual(open.motion.body.value, wide.openDistance)
        closed.configure(wide, animated: false)
        XCTAssertEqual(closed.motion.body.value, 0)
        XCTAssertEqual(closed.motion.state, .closed)
    }

    func testTheIdleDelayFollowsTheEventsBetweenOneAndAHalfFramesAndAThirtieth() {
        var run = run(layout())
        XCTAssertEqual(run.idleDelay, 1.5 / 60, accuracy: 1e-9)
        run.samples.add(0, at: 1)
        run.samples.add(1, at: 1.001)
        XCTAssertEqual(run.idleDelay, 1.5 / 120, accuracy: 1e-9)
        run.samples.add(2, at: 1.021)
        XCTAssertEqual(run.idleDelay, 0.03, accuracy: 1e-9)
        run.samples.add(3, at: 1.071)
        XCTAssertEqual(run.idleDelay, 1.0 / 30, accuracy: 1e-9)
    }

    func testTheButtonOnTopTakesAPointThatTwoButtonsShare() {
        let shared = (frame: CGRect(x: 0, y: 0, width: 50, height: 50), opacity: CGFloat(1), scale: CGFloat(1))
        for (direction, order, top) in [(CGFloat(1), [2, 1, 0], 0), (-1, [0, 1, 2], 2)] {
            let layout = layout(direction: direction)
            XCTAssertEqual(layout.drawingOrder, order)
            XCTAssertEqual(layout.button(at: CGPoint(x: 10, y: 10)) { _ in shared }, top)
        }
    }

    func testAClickOnTheWideButtonOfAReturningRowDoesNotReachTheOnesUnderIt() {
        for direction in [CGFloat(-1), 1] {
            let layout = layout(direction: direction), primary = direction > 0 ? 0 : 2
            var run = run(layout), covered = 0
            run.begin()
            _ = run.drag(to: 260 * direction, velocity: 0, sampledAt: 10, now: 10, reduceMotion: false)
            _ = run.drag(to: 200 * direction, velocity: 0, sampledAt: 11, now: 11, reduceMotion: false)
            _ = run.lift(at: 200 * direction, velocity: 0, sampledAt: 11, now: 11, cancelled: false, animated: true)
            for frame in 1...60 {
                run.catchUp(to: 11 + Double(frame) / 120)
                let header = layout.header(run.motion)
                let buttons = (0..<3).map { layout.buttonFrame(run.motion, $0, distance: header.distance) }
                for button in buttons.indices where button != primary && buttons[button].opacity > 0.1 && buttons[button].scale > 0.3 {
                    let shared = buttons[button].slot.intersection(buttons[primary].slot)
                    let point = CGPoint(x: header.strip.minX + shared.midX, y: 35)
                    guard !shared.isNull, shared.width > 1, header.strip.contains(point) else { continue }
                    covered += 1
                    XCTAssertEqual(layout.button(at: point, in: run.motion), primary)
                }
            }
            XCTAssertGreaterThan(covered, 0)
        }
    }

    func testAnOpenRowTakesClicksOnItsButtonsOnly() {
        for direction in [CGFloat(-1), 1] {
            let layout = layout(direction: direction), motion = opened(layout).motion
            let header = layout.header(motion)
            for i in 0..<3 {
                let slot = layout.buttonFrame(motion, i, distance: header.distance).slot
                XCTAssertEqual(layout.button(at: CGPoint(x: header.strip.minX + slot.midX, y: 35), in: motion), i)
            }
            XCTAssertNil(layout.button(at: CGPoint(x: 200, y: 35), in: motion))
            XCTAssertNil(layout.button(at: CGPoint(x: header.strip.midX, y: 35), in: run(layout).motion))
        }
    }

    func testAFadedOrSmallButtonTakesNoClicks() {
        let layout = layout(1), frame = CGRect(x: 0, y: 0, width: 50, height: 50)
        XCTAssertNil(layout.button(at: CGPoint(x: 10, y: 10)) { _ in (frame, 0.1, 1) })
        XCTAssertNil(layout.button(at: CGPoint(x: 10, y: 10)) { _ in (frame, 1, 0.3) })
        XCTAssertEqual(layout.button(at: CGPoint(x: 10, y: 10)) { _ in (frame, 0.2, 0.4) }, 0)
    }
}
