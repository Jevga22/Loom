@testable import Loom3D
import XCTest

final class ScenePluginPolicyTests: XCTestCase {
    func testClear() {
        let color = ScenePluginPolicy.premultipliedClearRGBA(packedBGRA: 0x804020FF)
        let alpha = 128.0 / 255
        XCTAssertEqual(color.r, alpha)
        XCTAssertEqual(color.g, 32.0 / 255 * alpha)
        XCTAssertEqual(color.b, 64.0 / 255 * alpha)
        XCTAssertEqual(color.a, alpha)
        XCTAssertEqual(ScenePluginPolicy.premultipliedClearRGBA(packedBGRA: 0x00FFFFFF).r, 0)
    }

    func testScaleAndTextures() {
        XCTAssertEqual(ScenePluginPolicy.backingScale(windowScale: 1, screenScale: 2), 1)
        XCTAssertEqual(ScenePluginPolicy.backingScale(windowScale: nil, screenScale: 1.5), 1.5)
        XCTAssertEqual(ScenePluginPolicy.backingScale(windowScale: nil, screenScale: nil), 2)
        var screenEvaluations = 0
        XCTAssertEqual(ScenePluginPolicy.backingScale(windowScale: 2, screenScale: { screenEvaluations += 1; return 1 }()), 2)
        XCTAssertEqual(screenEvaluations, 0)
        let still = ScenePluginPolicy.textureSize(width: 640.5, height: 480)
        XCTAssertEqual(still.width, 640)
        XCTAssertEqual(still.height, 480)
        let benchmark = ScenePluginPolicy.textureSize(width: 0, height: 0.5)
        XCTAssertEqual(benchmark.width, 1)
        XCTAssertEqual(benchmark.height, 1)
        XCTAssertEqual(ScenePluginPolicy.msPerFrame(elapsed: 0.25, frames: 10), 25)
    }

    func testCadence() {
        func active(_ pressing: Bool, _ keys: Bool, _ gesture: Bool) -> Bool {
            ScenePluginPolicy.isInputActive(now: 3, lastInteraction: 1.5, ambientAfter: 1.5, pressing: pressing, hasKeysDown: keys, gesture: gesture)
        }
        XCTAssertTrue(ScenePluginPolicy.recentInput(now: 2.99, lastInteraction: 1.5, ambientAfter: 1.5))
        XCTAssertFalse(active(false, false, false))
        XCTAssertTrue(active(true, false, false))
        XCTAssertTrue(active(false, true, false))
        XCTAssertTrue(active(false, false, true))
        XCTAssertTrue(ScenePluginPolicy.wantsFullRate(input: true, pending: false, idleFps: 10, motion: false))
        XCTAssertTrue(ScenePluginPolicy.wantsFullRate(input: false, pending: true, idleFps: 10, motion: false))
        XCTAssertFalse(ScenePluginPolicy.wantsFullRate(input: false, pending: false, idleFps: 10, motion: true))
        XCTAssertTrue(ScenePluginPolicy.wantsFullRate(input: false, pending: false, idleFps: 0, motion: true))
        XCTAssertEqual(ScenePluginPolicy.targetFps(fullRate: true, idleFps: 10, ambientFps: 60), 0)
        XCTAssertEqual(ScenePluginPolicy.targetFps(fullRate: false, idleFps: 10, ambientFps: 60), 10)
        XCTAssertEqual(ScenePluginPolicy.targetFps(fullRate: false, idleFps: 0, ambientFps: 60), 60)
    }
}
