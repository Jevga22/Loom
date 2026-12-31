import Foundation
import LoomCore
import XCTest
@testable import LoomUI

final class SoftwarePassesTests: XCTestCase {
    func testRGBAConversionIgnoresPaddingAndRejectsTruncatedRows() {
        let bytes = Data([64, 32, 16, 128, 255, 255, 255, 255, 0, 8, 4, 32])
        func convert(_ data: Data) -> Data? {
            LoomSoftwarePasses.blurred(data, width: 1, height: 2, stride: 8, passes: [], size: CGSize(width: 1, height: 2), scale: 1)
        }
        XCTAssertEqual(convert(bytes), Data([64, 32, 16, 128, 0, 8, 4, 32]))
        XCTAssertNil(convert(bytes.dropLast()))
    }

    func testBitmapRejectsInvalidDimensionsAndRowStrides() {
        for (width, height, stride) in [(0, 1, 0), (Int.max, 2, 4), (1, 2, 3), (1, 1, -1), (1, 2, Int.max)] {
            XCTAssertNil(LoomSoftwarePasses.blurred(Data(count: 8), width: width, height: height, stride: stride,
                                                    passes: [], size: .zero, scale: 1))
        }
    }

    func testDownscaleFactorStopsAtSigmaLimitOrSmallestDimension() {
        XCTAssertEqual(LoomSoftwarePasses.downscaleFactor(largestRadius: 16, width: 64, height: 16, scale: 1), 1)
        XCTAssertEqual(LoomSoftwarePasses.downscaleFactor(largestRadius: 16, width: 64, height: 16, scale: 2), 2)
        XCTAssertEqual(LoomSoftwarePasses.downscaleFactor(largestRadius: 100, width: 64, height: 16, scale: 1), 8)
        XCTAssertEqual(LoomSoftwarePasses.downscaleFactor(largestRadius: 100, width: 64, height: 3, scale: 1), 1)
    }

    func testLinearLightBlursPremultipliedColorWithoutChangingAlpha() throws {
        let pixels = Data([128, 128, 128, 128, 0, 0, 0, 128])
        func run(_ linear: Bool) throws -> Data {
            let pass = LoomShaderPass(name: nil, radius: 1, radiusY: 0, scale: 1, extendsEdges: true, linearLight: linear)
            return try XCTUnwrap(LoomSoftwarePasses.blurred(pixels, width: 2, height: 1, stride: 8, passes: [pass], size: CGSize(width: 2, height: 1), scale: 1))
        }
        let regular = try run(false), light = try run(true)
        XCTAssertEqual([regular[4], light[4]], [38, 75])
        XCTAssertEqual([regular[3], regular[7], light[3], light[7]], [128, 128, 128, 128])
    }

    func testWithinExtendsPixelsEvenWithoutBlur() {
        let pixels = Data([0, 0, 0, 0, 128, 64, 0, 128, 255, 255, 255, 255])
        let pass = LoomShaderPass(name: nil, radius: 0, scale: 1, within: SIMD4(1, 0, 1, 1))
        let result = LoomSoftwarePasses.blurred(pixels, width: 3, height: 1, stride: 12, passes: [pass], size: CGSize(width: 3, height: 1), scale: 1)
        XCTAssertEqual(result, Data([128, 64, 0, 128, 128, 64, 0, 128, 128, 64, 0, 128]))
    }

    func testBlurPassesRunInOrderAndRejectNamedShaders() {
        let pixels = Data([12, 0, 0, 255, 0, 30, 0, 255])
        let left = LoomShaderPass(name: nil, radius: 0, scale: 1, within: SIMD4(0, 0, 1, 1))
        let right = LoomShaderPass(name: nil, radius: 0, scale: 1, within: SIMD4(1, 0, 1, 1))
        func run(_ passes: [LoomShaderPass]) -> Data? {
            LoomSoftwarePasses.blurred(pixels, width: 2, height: 1, stride: 8, passes: passes, size: CGSize(width: 2, height: 1), scale: 1)
        }
        XCTAssertEqual(run([left, right]), Data([12, 0, 0, 255, 12, 0, 0, 255]))
        XCTAssertEqual(run([right, left]), Data([0, 30, 0, 255, 0, 30, 0, 255]))
        XCTAssertNil(run([left, LoomShaderPass(name: "grayscale", radius: 0, scale: 1)]))
    }
}
