import XCTest
@testable import LoomUI

final class RasterSpaceChromaticityTests: XCTestCase {
    func testChromaticComponentsThreshold() {
        XCTAssertFalse(LoomRasterSpace.isChromatic(red: 0.5, green: 0.5, blue: 0.5))
        XCTAssertFalse(LoomRasterSpace.isChromatic(red: 0.0, green: 24.0 / 255.0, blue: 0.0))
        XCTAssertTrue(LoomRasterSpace.isChromatic(red: 0.0, green: 25.0 / 255.0, blue: 0.0))
    }

    func testChromaticRGBAScan() {
        XCTAssertFalse(LoomRasterSpace.isChromaticRGBA([]))
        XCTAssertFalse(LoomRasterSpace.isChromaticRGBA([100, 100, 100, 255, 10, 34, 10, 255]))
        XCTAssertTrue(LoomRasterSpace.isChromaticRGBA([100, 100, 100, 255, 10, 35, 10, 255]))
        XCTAssertFalse(LoomRasterSpace.isChromaticRGBA([10, 20]))
    }
}
