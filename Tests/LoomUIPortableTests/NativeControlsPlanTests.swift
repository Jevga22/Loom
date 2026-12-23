import XCTest
@testable import LoomUI

final class NativeControlsPlanTests: XCTestCase {
    func testFadeAndMaskRules() {
        let clamped = LoomNativeControlsPlan.clampedVerticalFade(top: -0.2, bottom: 1.5)
        XCTAssertEqual(clamped.start, 0)
        XCTAssertEqual(clamped.end, 1)
        let inverted = LoomNativeControlsPlan.clampedVerticalFade(top: 0.7, bottom: 0.2)
        XCTAssertEqual(inverted.start, 0.7)
        XCTAssertEqual(inverted.end, 0.7)
        XCTAssertTrue(LoomNativeControlsPlan.shouldClipCorners(radius: 6))
        XCTAssertFalse(LoomNativeControlsPlan.shouldClipCorners(radius: 0))
        XCTAssertTrue(LoomNativeControlsPlan.shouldAnimateMask(duration: 0.2))
        XCTAssertFalse(LoomNativeControlsPlan.shouldAnimateMask(duration: 0))
        XCTAssertFalse(LoomNativeControlsPlan.shouldAnimateMask(duration: nil))
    }
}
