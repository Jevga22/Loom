import XCTest
@testable import LoomUI

final class SectionsPlanTests: XCTestCase {
    func testPageCountAndVisibility() {
        XCTAssertEqual(LoomSectionsPlan.clampedPageCount(0), 1)
        XCTAssertEqual(LoomSectionsPlan.clampedPageCount(4), 4)
        XCTAssertEqual(LoomSectionsPlan.contentAlpha(isParked: true), 0)
        XCTAssertEqual(LoomSectionsPlan.contentAlpha(isParked: false), 1)
        XCTAssertTrue(LoomSectionsPlan.shouldPreserveRunningAnimation(isDetached: false, hasRunningAnimation: true))
        XCTAssertFalse(LoomSectionsPlan.shouldPreserveRunningAnimation(isDetached: true, hasRunningAnimation: true))
        XCTAssertTrue(LoomSectionsPlan.shouldHandleAccessibilityHit(hasWindow: true, pageOrderCount: 2))
        XCTAssertFalse(LoomSectionsPlan.shouldHandleAccessibilityHit(hasWindow: false, pageOrderCount: 2))
        XCTAssertFalse(LoomSectionsPlan.shouldHandleAccessibilityHit(hasWindow: true, pageOrderCount: 1))
    }
}
