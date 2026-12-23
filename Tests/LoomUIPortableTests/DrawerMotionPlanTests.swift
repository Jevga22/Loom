import XCTest
@testable import LoomUI

final class DrawerMotionPlanTests: XCTestCase {
    func testNamedCurvesAndDefaults() {
        let fallback = LoomDrawerMotionPlan.named(nil)
        XCTAssertEqual(fallback.duration, 0.23, accuracy: 1e-9)
        XCTAssertEqual(fallback.enter, .easeOut)
        XCTAssertEqual(fallback.exit, .easeIn)
        XCTAssertEqual(fallback.scrimEnter, .easeOut)
        XCTAssertEqual(fallback.scrimExit, .easeIn)

        let circ = LoomDrawerMotionPlan.named("easeOutCirc", milliseconds: 300)
        XCTAssertEqual(circ.duration, 0.3, accuracy: 1e-9)
        XCTAssertEqual(circ.enter, .easeOutCirc)
        XCTAssertEqual(circ.scrimExit, .linear)

        let desktop = LoomDrawerMotionPlan.named("desktop", milliseconds: -50)
        XCTAssertEqual(desktop.duration, 0)
        XCTAssertEqual(desktop.enter, .cubic(0.16, 0.72, 0.24, 1))
        XCTAssertEqual(desktop.exit, .cubic(0.4, 0, 0.8, 0.4))

        let easeInOut = LoomDrawerMotionPlan.named("easeInOut", milliseconds: .infinity)
        XCTAssertEqual(easeInOut.duration, 0)
        XCTAssertEqual(easeInOut.enter, .easeInOut)
        XCTAssertEqual(easeInOut.exit, .easeInOut)
    }

    func testReduceMotionAndKeyDisposition() {
        let motion = LoomDrawerMotionPlan.named("easeOut", milliseconds: 200)
        XCTAssertEqual(motion.effectiveDuration(reducesMotion: false), 0.2, accuracy: 1e-9)
        XCTAssertEqual(motion.effectiveDuration(reducesMotion: true), 0)

        XCTAssertEqual(LoomDrawerMotionPlan.keyDisposition(isClosing: true, sameWindow: true, keyCode: 53, hasCommand: false), .passThrough)
        XCTAssertEqual(LoomDrawerMotionPlan.keyDisposition(isClosing: false, sameWindow: false, keyCode: 53, hasCommand: false), .passThrough)
        XCTAssertEqual(LoomDrawerMotionPlan.keyDisposition(isClosing: false, sameWindow: true, keyCode: 53, hasCommand: false), .dismiss)
        XCTAssertEqual(LoomDrawerMotionPlan.keyDisposition(isClosing: false, sameWindow: true, keyCode: 12, hasCommand: true), .passThrough)
        XCTAssertEqual(LoomDrawerMotionPlan.keyDisposition(isClosing: false, sameWindow: true, keyCode: 12, hasCommand: false), .swallow)
    }
}
