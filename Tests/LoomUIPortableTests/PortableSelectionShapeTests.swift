#if LOOM_PORTABLE
import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class PortableSelectionShapeTests: XCTestCase {
    func testAPathRoundsEveryCornerOfItsLines() {
        let path = LoomSelectionShape.path([CGRect(x: 0, y: 0, width: 60, height: 16), CGRect(x: 0, y: 16, width: 200, height: 16)], radius: 4)
        XCTAssertEqual(path.boundingBoxOfPath, CGRect(x: 0, y: 0, width: 200, height: 32))
        XCTAssertEqual(path.elements.filter { if case .curve = $0 { return true } else { return false } }.count, 6)
        let data = LoomSelectionShape.svg(path, offset: CGPoint(x: 10, y: 5))
        XCTAssertTrue(data.hasPrefix("M"))
        XCTAssertTrue(data.hasSuffix("Z"))
        XCTAssertFalse(data.contains("nan"))
        XCTAssertTrue(LoomSelectionShape.path([], radius: 4).isEmpty)
        XCTAssertEqual(LoomSelectionShape.svg(LoomSelectionShape.path([], radius: 4)), "")
    }

    func testABlockIsFilledUpToItsRoundCorners() throws {
        let rects = [CGRect(x: 10, y: 20, width: 40, height: 20)]
        let block = try XCTUnwrap(LoomSelectionShape.blockImage(rects, color: LoomColor.loomSRGB(red: 1, green: 0, blue: 0, alpha: 1), scale: 2, space: LoomRasterSpace.sRGB, outerRadius: 8, innerRadius: 4, flipped: true))
        let pixels = try XCTUnwrap(LoomBitmap.packedRows(block.image))
        func alpha(_ x: Int, _ y: Int) -> UInt8 { pixels[(y * block.image.width + x) * 4 + 3] }
        XCTAssertEqual(block.origin, CGPoint(x: 10, y: 20))
        XCTAssertEqual([block.image.width, block.image.height], [80, 40])
        XCTAssertEqual(alpha(40, 20), 255)
        XCTAssertEqual(alpha(0, 0), 0)
        XCTAssertEqual(alpha(79, 39), 0)
        XCTAssertEqual(alpha(0, 20), 255)
        let center = (20 * block.image.width + 40) * 4
        XCTAssertEqual(Array(pixels[center..<(center + 4)]), [0, 0, 255, 255])
        let rounded = (0..<16).flatMap { y in (0..<16).map { x in alpha(x, y) } }.reduce(0.0) { $0 + Double($1) / 255 }
        XCTAssertEqual(rounded, 64 * .pi, accuracy: 2)
    }

    func testAShorterLineLeavesARoundInnerCorner() throws {
        let rects = [CGRect(x: 0, y: 0, width: 20, height: 20), CGRect(x: 0, y: 20, width: 40, height: 20)]
        let block = try XCTUnwrap(LoomSelectionShape.blockImage(rects, color: LoomColor.loomSRGB(red: 0, green: 0, blue: 0, alpha: 0.5), scale: 1, space: LoomRasterSpace.sRGB, outerRadius: 6, innerRadius: 4, flipped: true))
        let pixels = try XCTUnwrap(LoomBitmap.packedRows(block.image))
        func alpha(_ x: Int, _ y: Int) -> UInt8 { pixels[(y * block.image.width + x) * 4 + 3] }
        XCTAssertEqual(alpha(10, 20), 128)
        XCTAssertGreaterThan(alpha(20, 19), 60)
        XCTAssertEqual(alpha(30, 10), 0)
        let ink = LoomTheme.rgb(0)
        for scale: CGFloat in [.infinity, .nan, -1, 0, 8193] {
            XCTAssertNil(LoomSelectionShape.blockImage(rects, color: ink, scale: scale, space: LoomRasterSpace.sRGB, outerRadius: 6, innerRadius: 4, flipped: true))
        }
        XCTAssertNil(LoomSelectionShape.blockImage([], color: ink, scale: 1, space: LoomRasterSpace.sRGB, outerRadius: 1, innerRadius: 1, flipped: true))
    }
}
#endif
