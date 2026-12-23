import Foundation
import LoomCore
import LoomCoreAnimation
import XCTest
@testable import LoomUI

private final class StubWindow: LoomHostWindow {
    var frame = CGRect.zero
    var windowNumber = 1
    var backingScaleFactor: CGFloat = 1
    var isKeyWindow = false
    var focusTarget: LoomFocusTarget?
    func convertPoint(toScreen point: CGPoint) -> CGPoint { point }
    func convertPoint(fromScreen point: CGPoint) -> CGPoint { point }
    func makeKeyAndOrderFront(_ sender: Any?) {}
}

private final class StubLink: LoomDisplayLink {
    let step: (LoomFrameTick) -> Void
    var rates: [LoomFrameRatePreference?] = []
    var isValid = true

    init(_ step: @escaping (LoomFrameTick) -> Void) { self.step = step }

    func setRate(_ rate: LoomFrameRatePreference?) { rates.append(rate) }
    func invalidate() { isValid = false }
}

private final class StubHost: LoomFrameHost, LoomFramePlayback {
    let window = StubWindow()
    var visible = true
    var playbackActive = true
    var screenRate: Int? = 120
    var links: [StubLink] = []
    var changed: (() -> Void)?

    var frameWindow: LoomHostWindow? { window }
    var frameScreenRate: Int? { screenRate }
    func showsFrames(ignoringOcclusion: Bool) -> Bool { visible || ignoringOcclusion }

    func makeDisplayLink(_ step: @escaping (LoomFrameTick) -> Void) -> LoomDisplayLink? {
        let link = StubLink(step)
        links.append(link)
        return link
    }

    func observeFrameWindow(_ window: LoomHostWindow, _ changed: @escaping () -> Void) -> () -> Void {
        self.changed = changed
        return { [weak self] in self?.changed = nil }
    }
}

private final class StubLayer: LoomAnimatedLayer {
    var frame = CGRect.zero
    var bounds = CGRect.zero
    var isHidden = false
    var paused = false
    var tracks: [LoomAnimationTimingTrack] = []

    func removeFromSuperlayer() {}
    func pauseAnimations() { paused = true }
    func resumeAnimations() { paused = false }
    func resetAnimations() { paused = false }
    func holdAnimations(at time: Double) { paused = true }
    func timingTracks(for keys: [String]) -> [LoomAnimationTimingTrack] { tracks }
}

final class FrameClockTests: XCTestCase {
    private var mode = LoomFramePacing.mode

    override func setUp() {
        super.setUp()
        mode = LoomFramePacing.mode
        LoomFramePacing.mode = .native
        LoomFrameClock.assumeVisible = false
    }

    override func tearDown() {
        LoomFramePacing.mode = mode
        super.tearDown()
    }

    func testRunsOnlyWhileSubscribedAndVisible() throws {
        let host = StubHost()
        let clock = LoomFrameClock(view: host)
        XCTAssertFalse(clock.isRunning)
        let stop = clock.add(maxFps: 0) { _ in }
        XCTAssertTrue(clock.isRunning)
        host.visible = false
        try XCTUnwrap(host.changed)()
        XCTAssertFalse(clock.isRunning)
        XCTAssertEqual(host.links.map(\.isValid), [false])
        host.visible = true
        try XCTUnwrap(host.changed)()
        XCTAssertTrue(clock.isRunning)
        host.playbackActive = false
        clock.refresh()
        XCTAssertFalse(clock.isRunning)
        host.playbackActive = true
        clock.refresh()
        stop()
        XCTAssertFalse(clock.isRunning)
        XCTAssertNil(host.changed)
    }

    func testDeliversTheLinkTargetAndClampsThePeriod() throws {
        let host = StubHost()
        let clock = LoomFrameClock(view: host)
        var steps: [Double] = []
        let stop = clock.add(maxFps: 0) { steps.append($0) }
        defer { stop() }
        let link = try XCTUnwrap(host.links.first)
        link.step(LoomFrameTick(timestamp: 1, target: 1.01))
        link.step(LoomFrameTick(timestamp: 1.01, target: 1.02))
        XCTAssertEqual(steps.count, 2)
        XCTAssertEqual(steps[0], 0)
        XCTAssertEqual(steps[1], 0.01, accuracy: 1e-9)
        XCTAssertEqual(clock.frameTarget, 1.02)
        XCTAssertEqual(clock.framePeriod, 0.01, accuracy: 1e-9)
        link.step(LoomFrameTick(timestamp: 2, target: 5))
        XCTAssertEqual(clock.framePeriod, 0.1)
    }

    func testAsksTheLinkForTheRateItsSubscribersNeed() throws {
        let host = StubHost()
        let clock = LoomFrameClock(view: host)
        let slow = clock.add(maxFps: 30) { _ in }
        let link = try XCTUnwrap(host.links.first)
        XCTAssertEqual(link.rates.last, LoomFrameRatePreference(minimum: 10, maximum: 30, preferred: 30))
        let full = clock.add(maxFps: 0) { _ in }
        XCTAssertEqual(link.rates.count, 2)
        XCTAssertNil(try XCTUnwrap(link.rates.last))
        full()
        LoomFramePacing.mode = .fixed(60)
        let fast = clock.add(maxFps: 0, fast: true) { _ in }
        XCTAssertEqual(link.rates.last, .steady(60))
        XCTAssertEqual(clock.rateDivisor, 2)
        fast()
        slow()
    }

    func testReleasingTheClockStopsItsLink() throws {
        let host = StubHost()
        var clock: LoomFrameClock? = LoomFrameClock(view: host)
        _ = clock?.add(maxFps: 0) { _ in }
        let link = try XCTUnwrap(host.links.first)
        XCTAssertTrue(link.isValid)
        clock = nil
        XCTAssertFalse(link.isValid)
        XCTAssertNil(host.changed)
    }

    func testLayerAnimationsPauseWhileHidden() throws {
        let host = StubHost(), layer = StubLayer()
        let clock = LoomFrameClock(view: host)
        clock.pauseAnimationsWhenHidden(in: layer)
        XCTAssertFalse(layer.paused)
        host.visible = false
        try XCTUnwrap(host.changed)()
        XCTAssertTrue(layer.paused)
        host.visible = true
        try XCTUnwrap(host.changed)()
        XCTAssertFalse(layer.paused)
        host.visible = false
        clock.refresh()
        clock.pauseAnimationsWhenHidden(in: nil)
        XCTAssertFalse(layer.paused)
    }

    func testFastSubscribersBatchFrameCommits() {
        let host = StubHost()
        let clock = LoomFrameClock(view: host)
        let stop = clock.add(maxFps: 0, fast: true) { _ in }
        XCTAssertTrue(LoomFrameCommit.defers)
        var order: [String] = []
        LoomFrameCommit.deliver { order.append("delivery") }
        XCTAssertEqual(order, [])
        LoomFrameCommit.frame { order.append("step") }
        XCTAssertEqual(order, ["delivery", "step"])
        stop()
        XCTAssertFalse(LoomFrameCommit.defers)
    }

    func testWorkAfterAnimationsWaitsForTheLastTrack() {
        let layer = StubLayer(), now = LoomHostClock.now
        XCTAssertFalse(LoomFrameCommit.afterAnimations(on: layer, keys: ["fade"]) {})
        LoomFrameCommit.beginFrames()
        defer { LoomFrameCommit.endFrames() }
        var ran = false
        layer.tracks = [LoomAnimationTimingTrack(repeatCount: 0, repeatDuration: 0, autoreverses: false, speed: 1, startTime: now + 3600, duration: 1)]
        XCTAssertTrue(LoomFrameCommit.afterAnimations(on: layer, keys: ["fade"]) { ran = true })
        LoomFrameCommit.runDueWork()
        XCTAssertFalse(ran)
        layer.tracks = [LoomAnimationTimingTrack(repeatCount: 0, repeatDuration: 0, autoreverses: false, speed: 1, startTime: now - 2, duration: 1)]
        XCTAssertTrue(LoomFrameCommit.afterAnimations(on: layer, keys: ["fade"]) { ran = true })
        LoomFrameCommit.runDueWork()
        XCTAssertTrue(ran)
        layer.tracks = [LoomAnimationTimingTrack(repeatCount: .infinity, repeatDuration: 0, autoreverses: false, speed: 1, startTime: nil, duration: 1)]
        XCTAssertFalse(LoomFrameCommit.afterAnimations(on: layer, keys: ["spin"]) {})
    }

    func testScreenFramesDeliverToEveryDueLink() {
        let frames = LoomScreenFrames()
        frames.isForeground = false
        var fast = 0, slow = 0
        let first = frames.link(maxFps: 0) { _ in fast += 1 }
        let second = frames.link(maxFps: 30) { _ in slow += 1 }
        for index in 0..<4 { frames.deliver(timestamp: 1 + Double(index) / 60, target: 1 + Double(index + 1) / 60, refresh: 1.0 / 60) }
        XCTAssertEqual(fast, 4)
        XCTAssertEqual(slow, 2)
        XCTAssertEqual(frames.vsyncPeriod, 1.0 / 60, accuracy: 1e-6)
        first.invalidate()
        frames.deliver(now: 2, period: 1.0 / 60)
        XCTAssertEqual(fast, 4)
        XCTAssertEqual(slow, 3)
        second.invalidate()
    }

    func testTweenFollowsItsCurveAndCompletesOnce() {
        let frames = LoomScreenFrames()
        frames.isForeground = false
        var time = 0.0, values: [CGFloat] = [], completions = 0
        let tween = LoomTween(duration: 1, from: 10, to: 20, curve: .timing("linear"), frames: frames, now: { time }, update: { values.append($0) }, completion: { completions += 1 })
        for step in [0.5, 1, 1.5] {
            time = step
            frames.deliver(now: 1 + step, period: 0.5)
        }
        XCTAssertEqual(values.count, 3)
        XCTAssertEqual(Double(values[1]), 15, accuracy: 0.01)
        XCTAssertEqual(values.last, 20)
        XCTAssertEqual(completions, 1)
        XCTAssertFalse(tween.isRunning)
    }
}
