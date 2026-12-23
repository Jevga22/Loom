@testable import LoomUI
import XCTest

final class GlassBackendPolicyTests: XCTestCase {
    func testRequestResolutionAndAbsolutePath() {
        let invalid = LoomGlassBackendPolicy(environment: ["TG_LOOM_GLASS_BACKEND": "other", "LOOM_GPUI_BUNDLE": "./a"])
        XCTAssertFalse(invalid.isRequestedByEnvironment)
        XCTAssertEqual(invalid.requested, .metal)
        XCTAssertNil(invalid.bundlePath)
        var policy = LoomGlassBackendPolicy(environment: ["TG_LOOM_GLASS_BACKEND": "gpui", "LOOM_GPUI_BUNDLE": "/a"])
        XCTAssertTrue(policy.isRequestedByEnvironment)
        XCTAssertEqual(policy.bundlePath, "/a")
        XCTAssertEqual(policy.active(hasGPUI: false), .metal)
        XCTAssertEqual(policy.active(hasGPUI: true), .gpui)
        XCTAssertFalse(policy.select(.gpui))
        XCTAssertTrue(policy.select(.metal))
        XCTAssertEqual(policy.active(hasGPUI: true), .metal)
    }

    func testReportsOnceButCountsEveryMiss() {
        var stats = LoomGlassDrawStats()
        stats.drew()
        XCTAssertTrue(stats.missed("texture"))
        XCTAssertFalse(stats.missed("texture"))
        XCTAssertTrue(stats.missed("buffer"))
        XCTAssertEqual(stats.draws, 1)
        XCTAssertEqual(stats.misses, 3)
    }
}
