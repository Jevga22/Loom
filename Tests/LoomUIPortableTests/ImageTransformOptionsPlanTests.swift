import XCTest
import LoomGeometry
@testable import LoomUI

final class ImageTransformOptionsPlanTests: XCTestCase {
    func testCacheKeyAndClampedSizes() {
        XCTAssertEqual(
            LoomImageTransformOptionsPlan.cacheKey(name: "avatar", size: CGSize(width: 40, height: 40), scale: 2, optionsKey: "r8"),
            "avatar|40.0x40.0@2.0|r8"
        )
        XCTAssertEqual(LoomImageTransformOptionsPlan.clampedSize(CGSize(width: 10, height: 20), topLeft: 8, topRight: 6), CGSize(width: 14, height: 20))
        XCTAssertEqual(LoomImageTransformOptionsPlan.drawingSize(boundingSize: CGSize(width: 0, height: 32)), CGSize(width: 1, height: 32))
    }

    func testPixelBufferValidationAndRowFlip() {
        XCTAssertTrue(LoomImageTransformOptionsPlan.hasValidPixelBuffer(bytesPerRow: 16, dataCount: 64, height: 4))
        XCTAssertFalse(LoomImageTransformOptionsPlan.hasValidPixelBuffer(bytesPerRow: 0, dataCount: 64, height: 4))
        XCTAssertFalse(LoomImageTransformOptionsPlan.hasValidPixelBuffer(bytesPerRow: 16, dataCount: 63, height: 4))
        XCTAssertFalse(LoomImageTransformOptionsPlan.hasValidPixelBuffer(bytesPerRow: 16, dataCount: 64, height: -1))

        XCTAssertEqual(LoomImageTransformOptionsPlan.copiedRowIndex(y: 1, height: 4, flippingRows: false), 1)
        XCTAssertEqual(LoomImageTransformOptionsPlan.copiedRowIndex(y: 1, height: 4, flippingRows: true), 2)
    }
}
