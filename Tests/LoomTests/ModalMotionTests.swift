import Foundation
import LoomCoreAnimation
import XCTest

final class ModalMotionTests: XCTestCase {
    private let control = CGRect(x: 4, y: 8, width: 20, height: 40)
    private let modal = CGRect(x: 100, y: 200, width: 220, height: 140)
    private let springs: ModalMotion.Springs = (
        .init(omega: 20.5, damping: 0.82),
        .init(omega: 22, damping: 0.74),
        .init(omega: 19, damping: 0.76)
    )

    func testUnderdampedChannelCarriesInitialVelocityAndSettlesAfterOvershoot() {
        let channel = ModalMotion.Channel(from: 10, to: 50, spring: springs.position, tolerance: 0.2, initialVelocity: -30)
        XCTAssertEqual(channel.value(at: 0), 10)
        XCTAssertEqual(channel.velocity(at: 0), -30)
        XCTAssertEqual(channel.value(at: 0.1), 36.84034349331269, accuracy: 1e-10)
        XCTAssertEqual(channel.velocity(at: 0.1), 251.16694161974942, accuracy: 1e-10)
        XCTAssertEqual(channel.settlingTime, 43.0 / 120, accuracy: 1e-12)
        XCTAssertGreaterThan(channel.value(at: 42.0 / 120), 50.2)
        XCTAssertLessThan(channel.value(at: channel.settlingTime), 50.2)
    }

    func testPlaybackCapsSlowMotionAndSnapsLastSampleToTarget() {
        let slow = ModalMotion.Spring(omega: 0.1, damping: 1)
        let motion = ModalMotion(control: control, modal: modal, opening: true, springs: (slow, springs.width, springs.height))
        XCTAssertEqual(motion.duration, 1.5)
        XCTAssertEqual(motion.playback(durationScale: 2).duration, 3)
        XCTAssertEqual(motion.playback(durationScale: 2).count, 361)
        XCTAssertEqual(motion.playback(durationScale: 0).count, 2)
        XCTAssertEqual(ModalMotion.elapsed(now: 4, beginTime: 3, durationScale: 2), 0.5)
        XCTAssertEqual(ModalMotion.elapsed(now: 2, beginTime: 3, durationScale: 1), 0)
        XCTAssertEqual(ModalMotion.elapsed(now: 4, beginTime: 3, durationScale: 0), 10000)
        XCTAssertEqual(motion.sample(at: 0).rect, control)
        XCTAssertLessThan(motion.sample(at: 0.99).rect.midX, modal.midX)
        XCTAssertEqual(motion.sample(at: 1).rect, modal)
    }

    func testClosingFromPresentedFrameKeepsControlAsSizeOrigin() {
        let presented = CGRect(x: 50, y: 80, width: 70, height: 115)
        let closing = ModalMotion(control: control, modal: modal, opening: false, startingFrame: presented, springs: springs)
        XCTAssertEqual(closing.sample(at: 0).rect, presented)
        XCTAssertEqual(closing.sample(at: 0).sizeFraction, 0.5)
        XCTAssertEqual(closing.sample(at: 1).rect, control)
        XCTAssertEqual(closing.sample(at: 1).sizeFraction, 0)
    }

    func testRetargetPreservesAllFourVelocitiesAndSizeProgressUntilSettled() {
        let motion = ModalMotion(control: control, modal: modal, opening: true, springs: springs)
        let target = CGRect(x: -20, y: 90, width: 300, height: 180)
        XCTAssertFalse(motion.canRetarget(to: modal))
        XCTAssertFalse(motion.canRetarget(to: CGRect(x: 0, y: 0, width: 0.9, height: 1)))
        XCTAssertFalse(motion.canRetarget(to: CGRect(x: 0, y: 0, width: 1, height: 0.9)))
        XCTAssertTrue(motion.canRetarget(to: CGRect(x: 0, y: 0, width: 1, height: 1)))
        let time = motion.duration * 0.125
        XCTAssertEqual(motion.sample(at: 0.125).rect.width, 96.9512515198134, accuracy: 1e-9)
        XCTAssertEqual(motion.sample(at: 0.125).rect.height, 70.94645637620977, accuracy: 1e-9)
        let next = motion.retargeted(to: target, at: time, springs: springs)
        for (before, after) in zip(motion.channels, next.channels) {
            XCTAssertEqual(after.value(at: 0), before.value(at: time), accuracy: 1e-10)
            XCTAssertEqual(after.velocity(at: 0), before.velocity(at: time), accuracy: 1e-10)
        }
        XCTAssertEqual(next.sample(at: 0).sizeFraction, motion.sample(at: 0.125).sizeFraction, accuracy: 1e-10)
        XCTAssertEqual(next.sample(at: 1).rect, target)
        let settled = motion.retargeted(to: target, at: motion.duration, springs: springs)
        XCTAssertEqual(settled.sample(at: 0).rect, modal)
        XCTAssertEqual(settled.sample(at: 0).sizeFraction, 1)
        XCTAssertTrue(settled.channels.allSatisfy { $0.velocity(at: 0) == 0 })
    }
}
