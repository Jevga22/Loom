import Foundation
import LoomCoreAnimation
import XCTest

final class ModalMotionTests: XCTestCase {
    private let control = CGRect(x: 4, y: 8, width: 20, height: 40)
    private let modal = CGRect(x: 100, y: 200, width: 220, height: 140)

    func testClosingFromPresentedFrameKeepsControlAsSizeOrigin() {
        let presented = CGRect(x: 50, y: 80, width: 70, height: 115)
        let closing = ModalMotion(control: control, modal: modal, opening: false, startingFrame: presented)
        XCTAssertEqual(closing.sample(at: 0).rect, presented)
        XCTAssertEqual(closing.sample(at: 0).sizeFraction, 0.5)
        XCTAssertEqual(closing.sample(at: 1).rect, control)
        XCTAssertEqual(closing.sample(at: 1).sizeFraction, 0)
    }

    func testRetargetPreservesAllFourVelocitiesAndSizeProgressUntilSettled() {
        let motion = ModalMotion(control: control, modal: modal, opening: true)
        let target = CGRect(x: -20, y: 90, width: 300, height: 180)
        let time = motion.duration * 0.125
        XCTAssertEqual(motion.sample(at: 0.125).rect.width, 96.9512515198134, accuracy: 1e-9)
        XCTAssertEqual(motion.sample(at: 0.125).rect.height, 70.94645637620977, accuracy: 1e-9)
        let next = motion.retargeted(to: target, timing: (time * 2, 0, 2))
        let before = motion.sample(at: 0.125).rect
        let after = next.sample(at: 0).rect
        XCTAssertEqual(after.midX, before.midX, accuracy: 1e-10)
        XCTAssertEqual(after.midY, before.midY, accuracy: 1e-10)
        XCTAssertEqual(after.width, before.width, accuracy: 1e-10)
        XCTAssertEqual(after.height, before.height, accuracy: 1e-10)
        XCTAssertEqual(next.tracks.0.initial_velocity, 1676.526824254689, accuracy: 1e-10)
        XCTAssertEqual(next.tracks.1.initial_velocity, 2069.9974054573204, accuracy: 1e-10)
        XCTAssertEqual(next.tracks.2.initial_velocity, 1945.7736104042858, accuracy: 1e-10)
        XCTAssertEqual(next.tracks.3.initial_velocity, 829.2159646109561, accuracy: 1e-10)
        let (x, y, width, height) = next.tracks
        for (track, value) in zip([x, y, width, height], [before.midX, before.midY, before.width, before.height]) {
            XCTAssertEqual(track.from, value, accuracy: 1e-10)
        }
        XCTAssertEqual(next.sample(at: 0).sizeFraction, motion.sample(at: 0.125).sizeFraction, accuracy: 1e-10)
        XCTAssertEqual(next.sample(at: 1).rect, target)
        let settled = motion.retargeted(to: target, timing: (motion.duration, 0, 1))
        XCTAssertEqual(settled.sample(at: 0).rect, modal)
        XCTAssertEqual(settled.sample(at: 0).sizeFraction, 1)
        let (sx, sy, sw, sh) = settled.tracks
        XCTAssertTrue([sx, sy, sw, sh].allSatisfy { $0.initial_velocity == 0 })
    }
}
