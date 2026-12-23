import LoomCore
@testable import LoomUI
import XCTest

final class ChartHoverMotionPolicyTests: XCTestCase {
    func testMotionFollowsTheOptionsAndClearingRedrawsFilledPlots() {
        XCTAssertTrue(ChartPieHoverPolicy.shouldTick(animated: true, reduceMotion: false))
        XCTAssertFalse(ChartPieHoverPolicy.shouldTick(animated: true, reduceMotion: true))
        XCTAssertFalse(ChartPieHoverPolicy.shouldTick(animated: false, reduceMotion: false))
        XCTAssertEqual(ChartType.allCases.filter(ChartHoverClearPolicy.redrawPlot), [.bars, .stackedBars, .pie])
    }

    func testMotionDecisionsAndStep() {
        typealias Tick = ChartMotionTickPolicy
        XCTAssertEqual(Tick.sync(animate: false, hasRenderedOnce: true, isMoving: true), .settle)
        XCTAssertEqual(Tick.sync(animate: true, hasRenderedOnce: false, isMoving: true), .settle)
        XCTAssertEqual(Tick.sync(animate: true, hasRenderedOnce: true, isMoving: true), .startTicking)
        XCTAssertEqual(Tick.sync(animate: true, hasRenderedOnce: true, isMoving: false), .snap)
        var motion = ChartMotion()
        motion.snapPie(to: .init(sliceCount: 1, slice: nil))
        let pie = ChartMotion.PieHover(sliceCount: 1, slice: 0)
        XCTAssertFalse(Tick.step(&motion, elapsed: 0.02, toward: 0...1, pie: pie))
        XCTAssertGreaterThan(motion.piePop[0], 0)
        motion.settle(pie: pie)
        XCTAssertTrue(Tick.step(&motion, elapsed: 0.02, toward: 0...1, pie: pie))
    }
}
