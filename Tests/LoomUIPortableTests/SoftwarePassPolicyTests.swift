import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class SoftwarePassPolicyTests: XCTestCase {
    func testAcceptsOnlyIdentityBlurPasses() {
        let blur = LoomShaderPass(name: nil, radius: 4, scale: 1)
        XCTAssertTrue(LoomSoftwarePassPolicy.supports(name: "identity", passes: [blur]))
        XCTAssertFalse(LoomSoftwarePassPolicy.supports(name: "identity", passes: [LoomShaderPass(name: "copy", radius: 0, scale: 1)]))
        XCTAssertFalse(LoomSoftwarePassPolicy.supports(name: "other", passes: [blur]))
    }

    func testPixelAndRGBAConstraints() {
        XCTAssertTrue(LoomSoftwarePassPolicy.acceptsPixels(width: 4, height: 3, maxPixels: 12))
        XCTAssertFalse(LoomSoftwarePassPolicy.acceptsPixels(width: 0, height: 3, maxPixels: 12))
        XCTAssertFalse(LoomSoftwarePassPolicy.acceptsPixels(width: 5, height: 3, maxPixels: 12))
        XCTAssertTrue(LoomSoftwarePassPolicy.isReadableRGBA32(bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: 20, width: 4, isPremultipliedLast: true, isDefaultByteOrder: true))
        XCTAssertFalse(LoomSoftwarePassPolicy.isReadableRGBA32(bitsPerComponent: 16, bitsPerPixel: 32, bytesPerRow: 20, width: 4, isPremultipliedLast: true, isDefaultByteOrder: true))
    }

    func testRadiusAndDownscalePolicy() {
        let passes = [LoomShaderPass(name: nil, radius: 2, radiusY: 7, scale: 1)]
        XCTAssertEqual(LoomSoftwarePassPolicy.largestRadius(passes), 7)
        XCTAssertNil(LoomSoftwarePassPolicy.downscaleTarget(width: 100, height: 80, factor: 1))
        XCTAssertEqual(LoomSoftwarePassPolicy.downscaleTarget(width: 100, height: 80, factor: 2)?.width, 50)
        XCTAssertEqual(LoomSoftwarePassPolicy.downscaleTarget(width: 100, height: 80, factor: 2)?.height, 40)
    }

    func testWorkKeepsOnlyLatestGeneration() {
        let work = LoomSoftwarePassWork()
        let first = work.next()
        let second = work.next()
        XCTAssertFalse(work.isLatest(first))
        XCTAssertTrue(work.isLatest(second))
    }
}
