import LoomCore
@testable import LoomUI
import XCTest

final class MediaScrollContainerPolicyTests: XCTestCase {
    func testPlaneOrderAndAttachment() {
        typealias Policy = LoomMediaScrollContainerPolicy
        XCTAssertEqual(Policy.insertion(raisedAttached: true, overlayAttached: true), .belowRaised)
        XCTAssertEqual(Policy.insertion(raisedAttached: false, overlayAttached: true), .belowOverlay)
        XCTAssertEqual(Policy.insertion(raisedAttached: false, overlayAttached: false), .top)
        XCTAssertEqual(Policy.plane(raised: false, overlay: true, above: true), .overlay)
        XCTAssertEqual(Policy.raisedCeiling(in: [.media, .overlay, .above]), 1)
        XCTAssertEqual(Policy.raisedCeiling(in: [.above, .overlay]), 0)
        let frame = CGRect(x: 2, y: 4, width: 10, height: 20)
        XCTAssertNil(Policy.follow(contentOrigin: frame.origin, contentSize: frame.size, currentFrame: frame))
        XCTAssertEqual(Policy.follow(contentOrigin: frame.origin, contentSize: frame.size, currentFrame: .zero), frame)
        XCTAssertTrue(Policy.allowsRaisedHost(isVerticalScroll: true, attached: true, mediaFollowsScroll: false, hostedViewsFollowScroll: true))
        XCTAssertFalse(Policy.allowsRaisedHost(isVerticalScroll: true, attached: false, mediaFollowsScroll: true, hostedViewsFollowScroll: true))
    }
}
