import CLoomBridge
import LoomCore
import XCTest
@testable import LoomUI

final class PortablePNGTests: XCTestCase {
    private func rgba(_ drawing: LoomPictureDrawing) throws -> [UInt8] {
        let image = try XCTUnwrap(drawing.image())
        return Array(try XCTUnwrap(LoomImage(image).pixels).premultipliedRGBA)
    }

    private func readBE32(_ bytes: [UInt8], at offset: Int) -> UInt32 {
        (UInt32(bytes[offset]) << 24)
            | (UInt32(bytes[offset + 1]) << 16)
            | (UInt32(bytes[offset + 2]) << 8)
            | UInt32(bytes[offset + 3])
    }

    func testEncodeRGBASupportsMultiBlockFaceTextureSize() throws {
        let w = 256
        let h = 128
        var drawing = LoomPictureDrawing(size: CGSize(width: w, height: h), space: LoomRasterSpace.sRGB)
        drawing.fill(drawing.bounds, .loomRGB(0xdde4ee))
        drawing.clip(to: CGRect(x: 89.6, y: 38.4, width: 76.8, height: 43.52), cornerRadius: 14)
        drawing.fill(drawing.bounds, .loomRGB(0x1a2333))
        let pixels = try rgba(drawing)
        XCTAssertEqual(Array(pixels[0 ..< 4]), [0xdd, 0xe4, 0xee, 255])
        let center = (60 * w + 128) * 4
        XCTAssertEqual(Array(pixels[center ..< center + 4]), [0x1a, 0x23, 0x33, 255])

        let png = try XCTUnwrap(LoomPortablePNG.encodeRGBA(width: w, height: h, pixels: pixels))
        let idatLen = Int(readBE32(png, at: 33))
        let rawBytes = (w * 4 + 1) * h
        XCTAssertGreaterThan(idatLen, 2 + rawBytes + 4)
        let idatType = 37
        let end = idatType + 4 + idatLen
        var crc: UInt64 = 0
        XCTAssertEqual(loom_wire_bytes_checksum(LOOM_WIRE_BYTES_CRC32, png, png.count, idatType, end, &crc), LOOM_BRIDGE_DONE)
        XCTAssertEqual(crc, UInt64(readBE32(png, at: end)))
    }

    func testFaceTextureClipsOverflowAndRejectsNonFiniteInputs() throws {
        XCTAssertNil(LoomBitmapPlan(width: Int.max, height: 2))
        var drawing = LoomPictureDrawing(size: CGSize(width: 2, height: 2), space: LoomRasterSpace.sRGB)
        drawing.mirror(vertically: true)
        let empty = [UInt8](repeating: 0, count: 16)
        XCTAssertEqual(try rgba(drawing), empty)

        drawing.fill(CGRect(x: CGFloat(Int.max - 1), y: 0, width: 10, height: 1), .loomRGB(0xff0000))
        XCTAssertEqual(try rgba(drawing), empty)

        drawing.fill(CGRect(x: 1, y: 1, width: CGFloat(Int.max), height: CGFloat(Int.max)).intersection(drawing.bounds), .loomRGB(0x00ff00))
        let before = try rgba(drawing)
        XCTAssertEqual(Array(before[12 ..< 16]), [0, 255, 0, 255])
        for rect in [CGRect(x: CGFloat.nan, y: 0, width: 2, height: 2),
                     CGRect(x: 0, y: 0, width: CGFloat.infinity, height: 2),
                     CGRect(x: 1e30, y: 0, width: 2, height: 2)] {
            drawing.isolated {
                $0.clip(to: rect, cornerRadius: 1)
                $0.fill($0.bounds, .loomRGB(0x0000ff))
            }
            XCTAssertEqual(try rgba(drawing), before)
        }
    }
}
