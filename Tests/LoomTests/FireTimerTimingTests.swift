import XCTest
import LoomCore

final class FireTimerTimingTests: XCTestCase {
    func testPaletteStepUsesOnlyAdjacentRGBComponents() {
        let a = SIMD4<Double>(0, 0, 0, 1)
        let b = SIMD4<Double>(0.25, 0.5, 0.125, 0)
        XCTAssertEqual(FireTimerBlend([]).perSecondStep, 0)
        XCTAssertEqual(FireTimerBlend([a]).perSecondStep, 0)
        XCTAssertEqual(FireTimerBlend([a, nil, b]).perSecondStep, 0)
        XCTAssertEqual(FireTimerBlend([a, b, a]).perSecondStep, 1)
    }

    func testSparksSurviveTimesThatNoIntegerHolds() {
        let geometry = FireTimerGeometry.make(CGSize(width: 40, height: 40), lineWidth: 2)
        for timeout in [1e17, 1e18, 1e30, 1e300, .greatestFiniteMagnitude, .infinity, .nan] {
            for remaining in [0, 10, 0.5 * timeout, 0.99 * timeout, timeout, .infinity, .nan] {
                XCTAssertLessThan(FireTimerEmitter.sparks(geometry, timeout: timeout, remaining: remaining).count, 1000, "\(timeout) \(remaining)")
            }
        }
    }

    func testBlendSurvivesProgressThatIsNotFinite() {
        let blend = FireTimerBlend([SIMD4(0, 0, 0, 1), SIMD4(1, 1, 1, 1), SIMD4(0, 0, 0, 1)])
        for progress in [-Double.infinity, .infinity, .nan, -1e300, 1e300] {
            XCTAssertTrue((0...1).contains(blend.at(progress).index), "\(progress)")
        }
    }

    func testGeometryAndAnglesMatchTheHostDrawing() {
        let geometry = FireTimerGeometry.make(CGSize(width: 50, height: 30), lineWidth: 2)
        XCTAssertEqual(geometry.side, 49)
        XCTAssertEqual(geometry.origin, CGPoint(x: 1, y: -10))
        XCTAssertEqual(geometry.radius, 20.5)
        XCTAssertEqual(geometry.center, CGPoint(x: 24.5, y: 24.5))
        let head = geometry.head(.pi / 2)
        XCTAssertEqual(head.x, 24.5, accuracy: 0.000001)
        XCTAssertEqual(head.y, 45, accuracy: 0.000001)
        XCTAssertEqual(FireTimerTiming.share(8, timeout: 10), 0.8, accuracy: 0.000001)
        XCTAssertEqual(FireTimerTiming.share(11, timeout: 10), 0.99, accuracy: 0.000001)
        XCTAssertEqual(FireTimerTiming.angle(1), -.pi / 2, accuracy: 0.000001)
        XCTAssertEqual(FireTimerTiming.longitude(0), -.pi / 3, accuracy: 0.000001)
    }

    func testCountdownPausesAndResumesWithoutMovingTheDeadline() {
        var countdown = FireTimerCountdown()
        countdown.retime(paused: false, at: 10)
        XCTAssertEqual(countdown.remaining(deadline: 30, timeout: 20, at: 15), 15)
        countdown.setPaused(true, at: 15)
        XCTAssertEqual(countdown.remaining(deadline: 30, timeout: 20, at: 25), 15)
        countdown.setPaused(false, at: 25)
        XCTAssertEqual(countdown.remaining(deadline: 30, timeout: 20, at: 30), 10)
        countdown.retime(paused: true, at: 30)
        XCTAssertEqual(countdown.remaining(deadline: 50, timeout: 20, at: 40), 20)
    }

    func testPaceWaitsThroughTheInitialHoldAndThenFollowsPixels() {
        XCTAssertNil(FireTimerPace.delay(remaining: 0, timeout: 10, radius: 20, scale: 2, wall: 0, colorCount: 1, perSecondStep: 0))
        XCTAssertEqual(FireTimerPace.delay(remaining: 10, timeout: 10, radius: 20, scale: 2, wall: 0, colorCount: 1, perSecondStep: 0) ?? 0, 0.1, accuracy: 0.000001)
        XCTAssertEqual(FireTimerPace.delay(remaining: 8, timeout: 10, radius: 20, scale: 2, wall: 0, colorCount: 1, perSecondStep: 0) ?? 0, 0.5 / (8 * .pi), accuracy: 0.000001)
    }

    func testPaceAlignsColorStepsToWholeSeconds() {
        let delay = FireTimerPace.delay(remaining: 100, timeout: 100, radius: 20, scale: 2, wall: 4.25, colorCount: 2, perSecondStep: 2)
        XCTAssertEqual(delay ?? 0, 0.751, accuracy: 0.000001)
    }

    func testWakeSchedulingSeparatesHalfAndPausedTimeout() {
        XCTAssertEqual(FireTimerWake.due(now: 10, deadline: 30, timeout: 20, remaining: 15, hasEvents: true, halfSent: false, timeoutSent: false, paused: false) ?? 0, 20, accuracy: 0.000001)
        XCTAssertEqual(FireTimerWake.due(now: 21, deadline: 30, timeout: 20, remaining: 15, hasEvents: true, halfSent: true, timeoutSent: false, paused: false) ?? 0, 36, accuracy: 0.000001)
        XCTAssertNil(FireTimerWake.due(now: 21, deadline: 30, timeout: 20, remaining: 15, hasEvents: true, halfSent: true, timeoutSent: false, paused: true))
        XCTAssertNil(FireTimerWake.due(now: 21, deadline: 30, timeout: 20, remaining: 15, hasEvents: false, halfSent: false, timeoutSent: false, paused: false))
    }

    func testWakeEventsUseTheSameThresholdsAsTheHost() {
        let initial = FireTimerWake.events(now: 19.998, deadline: 30, timeout: 20, remaining: 10, hasEvents: true, halfSent: false, timeoutSent: false, paused: false)
        XCTAssertFalse(initial.half)
        XCTAssertFalse(initial.timeout)
        let half = FireTimerWake.events(now: 20, deadline: 30, timeout: 20, remaining: 10, hasEvents: true, halfSent: false, timeoutSent: false, paused: false)
        XCTAssertTrue(half.half)
        let timeout = FireTimerWake.events(now: 30, deadline: 30, timeout: 20, remaining: 0.001, hasEvents: true, halfSent: true, timeoutSent: false, paused: false)
        XCTAssertTrue(timeout.timeout)
        let paused = FireTimerWake.events(now: 30, deadline: 30, timeout: 20, remaining: 0, hasEvents: true, halfSent: true, timeoutSent: false, paused: true)
        XCTAssertFalse(paused.timeout)
    }

    func testInfiniteDeadlineStaysAtTheFullTimeout() {
        let countdown = FireTimerCountdown()
        XCTAssertEqual(countdown.remaining(deadline: .infinity, timeout: 7, at: 100), 7)
    }

    func testStateRestartsOnANewDeadlineAndKeepsPausesOtherwise() {
        var state = FireTimerState()
        XCTAssertTrue(state.set(deadline: 110, timeout: 20, paused: false, at: 100))
        XCTAssertFalse(state.set(deadline: 110, timeout: 20, paused: false, at: 101))
        XCTAssertTrue(state.set(deadline: 110, timeout: 20, paused: true, at: 102))
        XCTAssertEqual(state.remaining(at: 105), 8)
        XCTAssertTrue(state.set(deadline: 110, timeout: 20, paused: false, at: 106))
        XCTAssertEqual(state.remaining(at: 107), 7)
        XCTAssertTrue(state.set(deadline: 120, timeout: 20, paused: false, at: 107))
        XCTAssertEqual(state.remaining(at: 107), 13)
    }

    func testStateSendsEachEventOnceUntilRestarted() {
        var state = FireTimerState()
        _ = state.set(deadline: 110, timeout: 20, paused: false, at: 95)
        XCTAssertEqual(state.due(at: 95, hasEvents: true), 100)
        XCTAssertEqual(state.events(at: 95, hasEvents: true), [])
        XCTAssertEqual(state.events(at: 100, hasEvents: true), [.half])
        XCTAssertEqual(state.events(at: 101, hasEvents: true), [])
        XCTAssertEqual(state.due(at: 101, hasEvents: true), 110)
        XCTAssertEqual(state.events(at: 110, hasEvents: true), [.timeout])
        XCTAssertNil(state.due(at: 110, hasEvents: true))
        _ = state.set(deadline: 110, timeout: 20, paused: false, restart: true, at: 111)
        XCTAssertEqual(state.events(at: 111, hasEvents: true), [.half, .timeout])
    }

    func testStateWithoutADeadlineNeverCounts() {
        var state = FireTimerState()
        _ = state.set(deadline: 0, timeout: 20, paused: false, at: 1)
        XCTAssertFalse(state.timed)
        XCTAssertEqual(state.remaining(at: 1), 0)
        _ = state.set(deadline: .infinity, timeout: 20, paused: false, at: 1)
        XCTAssertTrue(state.timed)
        XCTAssertFalse(state.counting)
        XCTAssertNil(state.due(at: 1, hasEvents: true))
    }

    func testBlendStepsOnWholeSecondsBetweenNeighbours() throws {
        let blend = FireTimerBlend([SIMD4(0, 0, 0, 1), SIMD4(1, 0.5, 0, 1), SIMD4(1, 1, 1, 0)])
        XCTAssertNil(FireTimerBlend.progress(deadline: .infinity, timeout: 10, wall: 0))
        XCTAssertNil(FireTimerBlend.progress(deadline: 0, timeout: 10, wall: 0))
        XCTAssertEqual(FireTimerBlend.progress(deadline: 110.9, timeout: 10, wall: 105.9), 0.5)
        XCTAssertEqual(blend.at(-1).color, SIMD4(0, 0, 0, 1))
        XCTAssertEqual(blend.at(0.25).color, SIMD4(0.5, 0.25, 0, 1))
        XCTAssertEqual(blend.at(2).color, SIMD4(1, 1, 1, 0))
        XCTAssertEqual(blend.perSecondStep, 2)
        XCTAssertNil(FireTimerBlend([nil, SIMD4(1, 1, 1, 1)]).at(0.5).color)
    }

    func testSparksLeaveTheHeadAndFade() {
        let geometry = FireTimerGeometry.make(CGSize(width: 50, height: 50), lineWidth: 2)
        XCTAssertEqual(FireTimerEmitter.sparks(geometry, timeout: 10, remaining: 9.95), [])
        XCTAssertEqual(FireTimerEmitter.sparks(geometry, timeout: 10, remaining: 0), [])
        let sparks = FireTimerEmitter.sparks(geometry, timeout: 10, remaining: 5)
        XCTAssertEqual(sparks, FireTimerEmitter.sparks(geometry, timeout: 10, remaining: 5))
        XCTAssertTrue((30...54).contains(sparks.count))
        XCTAssertTrue(sparks.allSatisfy { $0.opacity > 0 && $0.opacity <= 1 })
        for spark in sparks {
            let away = hypot(spark.position.x - geometry.center.x, spark.position.y - geometry.center.y)
            XCTAssertEqual(away, geometry.radius, accuracy: 6.5)
        }
    }
}
