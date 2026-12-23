import XCTest
import LoomGeometry
@testable import LoomUI

final class PopoverAnchorPolicyTests: XCTestCase {
    func testPresentationAndAnchorGuards() {
        XCTAssertTrue(LoomPopoverAnchorPolicy.canPresent(
            hasParent: true, isDescendant: false, hasSuperview: false, hasAnchor: true,
            size: CGSize(width: 120, height: 80)
        ))
        XCTAssertFalse(LoomPopoverAnchorPolicy.canPresent(
            hasParent: false, isDescendant: false, hasSuperview: false, hasAnchor: true,
            size: CGSize(width: 120, height: 80)
        ))
        XCTAssertFalse(LoomPopoverAnchorPolicy.canPresent(
            hasParent: true, isDescendant: true, hasSuperview: false, hasAnchor: true,
            size: CGSize(width: 120, height: 80)
        ))
        XCTAssertFalse(LoomPopoverAnchorPolicy.canPresent(
            hasParent: true, isDescendant: false, hasSuperview: false, hasAnchor: true,
            size: CGSize(width: 0, height: 80)
        ))
        XCTAssertTrue(LoomPopoverAnchorPolicy.hasValidSourceWindow(sourceHasWindow: true, sameWindow: true))
        XCTAssertFalse(LoomPopoverAnchorPolicy.hasValidSourceWindow(sourceHasWindow: true, sameWindow: false))
        XCTAssertEqual(
            LoomPopoverAnchorPolicy.clippedAnchor(
                CGRect(x: -10, y: 10, width: 50, height: 40),
                bounds: CGRect(x: 0, y: 0, width: 100, height: 100)
            ),
            CGRect(x: 0, y: 10, width: 40, height: 40)
        )
    }
}
