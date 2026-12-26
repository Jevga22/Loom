#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
import LoomGeometry
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class HostMotionCurveTests: XCTestCase {
    private static var clock = 0.0
    private let window = LoomViewWindow(size: CGSize(width: 200, height: 200))
    private lazy var view: LoomHostView = {
        let view = LoomHostView(frame: CGRect(x: 40, y: 20, width: 100, height: 60))
        window.root.addSubview(view)
        return view
    }()

    override func setUp() {
        super.setUp()
        Self.clock = max(LoomHostClock.now, LoomHostMotion.latest)
        LoomHostMotion.now = { Self.clock }
    }

    override func tearDown() {
        wait(10)
        LoomHostMotion.now = { LoomHostClock.now }
        super.tearDown()
    }

    private func wait(_ seconds: Double) {
        Self.clock += seconds
        LoomHostMotion.advance(to: Self.clock)
    }

    func testAChangedHostFollowsItsCurve() throws {
        let layer = try XCTUnwrap(view.layer)
        var ends = 0
        func half(_ shown: () -> Double) -> Double {
            wait(0.5)
            defer { wait(1) }
            return shown()
        }
        func x(_ curve: String) -> Double {
            view.setFrameOrigin(CGPoint(x: 140, y: 20))
            view.slide(from: CGPoint(x: -100, y: 0), .named(curve, 1)) { _ in ends += 1 }
            return half { Double(view.shownFrame.minX) }
        }
        func opacity(_ curve: LoomStageCurve) -> Double {
            view.alphaValue = 0
            layer.animateAlpha(from: 1, to: 0, duration: 1, timingFunction: curve) { _ in ends += 1 }
            return half { view.shownOpacity }
        }
        XCTAssertEqual(x("linear"), 90, accuracy: 0.5)
        XCTAssertEqual(x("easeOut"), 108, accuracy: 5)
        XCTAssertEqual(x("easeIn"), 72, accuracy: 5)
        XCTAssertEqual(view.shownFrame.minX, 140)
        XCTAssertEqual(opacity(.linear), 0.5, accuracy: 0.01)
        XCTAssertEqual(opacity(.easeOut), 0.32, accuracy: 0.05)
        XCTAssertEqual([view.alphaValue, CGFloat(view.shownOpacity)], [0, 0])
        XCTAssertEqual(ends, 5)
    }

    func testAHostShowsTheMotionOfItsLayer() throws {
        let layer = try XCTUnwrap(view.layer)
        var ends: [Bool] = []
        layer.animateAlpha(from: 0, to: 1, duration: 1, timingFunction: .linear) { ends.append($0) }
        view.slide(from: CGPoint(x: -40, y: 0), .named("linear", 1)) { ends.append($0) }
        wait(0.5)
        XCTAssertEqual(view.shownOpacity, 0.5, accuracy: 0.01)
        XCTAssertEqual(view.shownFrame.minX, 20, accuracy: 0.5)
        XCTAssertEqual([view.shownFrame, view.frame], [layer.shownFrame, layer.frame])
        XCTAssertTrue(layer.isMoving)
        view.setFrameOrigin(CGPoint(x: 120, y: 20))
        view.slide(from: CGPoint(x: -100, y: 0), .named("linear", 1), completion: nil)
        XCTAssertEqual(ends, [false])
        XCTAssertEqual(view.shownFrame.minX, 20, accuracy: 0.5)
        wait(0.6)
        XCTAssertEqual(ends, [false, true])
        XCTAssertEqual(view.shownFrame.minX, 80, accuracy: 0.5)
        layer.removeAnimation(forKey: "position")
        XCTAssertEqual(view.shownFrame.minX, 120)
        XCTAssertFalse(layer.isMoving)
    }
}
#endif
