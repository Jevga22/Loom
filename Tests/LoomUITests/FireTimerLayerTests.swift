import XCTest
import LoomGeometry
@testable import LoomUI

final class FireTimerLayerTests: XCTestCase {
    func testSparkEmitterFollowsTheCountdownAcrossAPause() throws {
        let timer = FireTimerLayer()
        defer { timer.reset() }
        var now = 100.0
        timer.clock = { now }
        let key = FireTimerLayer.Key(deadline: 160, timeout: 60, colors: [CGColor(gray: 1, alpha: 1)], lineWidth: 2, disc: 12, size: CGSize(width: 50, height: 50), scale: 2)
        timer.set(key, paused: false, restart: true)
        timer.visible = true
        XCTAssertNil(timer.emitter)

        now = 130
        timer.refresh()
        let emitter = try XCTUnwrap(timer.emitter)
        let head = emitter.emitterPosition
        XCTAssertEqual(head.x, 24.5, accuracy: 0.001)
        XCTAssertEqual(head.y, 45, accuracy: 0.001)
        XCTAssertEqual(emitter.animation(forKey: "birthRate")?.duration, 30)
        XCTAssertEqual(emitter.emitterCells?.first?.birthRate, 60)

        timer.set(key, paused: true, restart: false)
        XCTAssertEqual(emitter.speed, 0)
        XCTAssertNil(emitter.animationKeys())
        now += 10
        timer.set(key, paused: false, restart: false)
        XCTAssertTrue(timer.emitter === emitter)
        XCTAssertEqual(emitter.speed, 1)
        XCTAssertEqual(emitter.emitterPosition, head)
        XCTAssertEqual(emitter.animation(forKey: "emitterPosition")?.duration, 30)

        now = 171
        timer.refresh()
        XCTAssertTrue(emitter.isHidden)
        XCTAssertNil(emitter.animationKeys())
    }
}
