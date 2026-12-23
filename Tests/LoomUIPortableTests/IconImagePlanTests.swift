import XCTest
import LoomGeometry
@testable import LoomUI

final class IconImagePlanTests: XCTestCase {
    func testAcceptsVectorSizeAndPrepareRules() {
        XCTAssertTrue(LoomIconImagePlan.acceptsVectorSize(CGSize(width: 16, height: 16)))
        XCTAssertFalse(LoomIconImagePlan.acceptsVectorSize(CGSize(width: 0, height: 16)))
        XCTAssertFalse(LoomIconImagePlan.acceptsVectorSize(CGSize(width: 16, height: -1)))
        XCTAssertFalse(LoomIconImagePlan.acceptsVectorSize(CGSize(width: CGFloat.infinity, height: 16)))

        XCTAssertTrue(LoomIconImagePlan.shouldPrepare(scale: 1, rastered: []))
        XCTAssertTrue(LoomIconImagePlan.shouldPrepare(scale: 2, rastered: [1]))
        XCTAssertFalse(LoomIconImagePlan.shouldPrepare(scale: 2, rastered: [1, 2]))
        XCTAssertFalse(LoomIconImagePlan.shouldPrepare(scale: 3, rastered: []))
    }

    func testMatchingMaskIndex() {
        let sizes = [(width: 16, height: 16), (width: 32, height: 32)]
        XCTAssertEqual(LoomIconImagePlan.matchingMaskIndex(pixelsWide: 32, pixelsHigh: 32, maskSizes: sizes), 1)
        XCTAssertNil(LoomIconImagePlan.matchingMaskIndex(pixelsWide: 0, pixelsHigh: 0, maskSizes: sizes))
        XCTAssertNil(LoomIconImagePlan.matchingMaskIndex(pixelsWide: 24, pixelsHigh: 24, maskSizes: sizes))
    }

    func testBitmapBytesHandlesOverflow() {
        XCTAssertEqual(LoomIconImagePlan.bitmapBytes(bytesPerRow: 64, height: 16), 1024)
        XCTAssertEqual(LoomIconImagePlan.bitmapBytes(bytesPerRow: 0, height: 16), 0)
        XCTAssertEqual(LoomIconImagePlan.bitmapBytes(bytesPerRow: Int.max, height: 2), Int.max)
    }
}
