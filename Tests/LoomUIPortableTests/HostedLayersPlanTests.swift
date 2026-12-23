import XCTest
@testable import LoomUI

final class HostedLayersPlanTests: XCTestCase {
    func testReuseAndSamplingGuards() {
        XCTAssertTrue(LoomHostedLayersPlan.shouldReusePlaybackKey(previousIdentity: "a", nextIdentity: "a"))
        XCTAssertFalse(LoomHostedLayersPlan.shouldReusePlaybackKey(previousIdentity: "a", nextIdentity: "b"))
        XCTAssertFalse(LoomHostedLayersPlan.shouldReusePlaybackKey(previousIdentity: nil, nextIdentity: "a"))
        XCTAssertTrue(LoomHostedLayersPlan.shouldApplySampling("linear"))
        XCTAssertFalse(LoomHostedLayersPlan.shouldApplySampling(""))
        XCTAssertFalse(LoomHostedLayersPlan.shouldApplySampling(nil))
    }
}
