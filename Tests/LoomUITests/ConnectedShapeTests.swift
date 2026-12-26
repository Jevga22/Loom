import AppKit
import XCTest
import LoomUI

final class ConnectedShapeTests: XCTestCase {
    private let lines = [CGRect(x: -4, y: 3, width: 40, height: 12), CGRect(x: 6, y: 15, width: 20, height: 12)]

    func testJoinedLinesRespectAlignmentAndBlockOrigin() throws {
        let frames: [(CGRect, CGFloat)] = [(CGRect(x: 1, y: 3, width: 40, height: 12), 0),
                                            (CGRect(x: 0, y: 15, width: 36, height: 12), 1),
                                            (CGRect(x: 0, y: 27, width: 30, height: 12), 0.5)]
        let rects = LoomSelectionShape.lineRects(frames, width: 60, join: 10, padding: (5, 3, 2))
        XCTAssertEqual(rects, [CGRect(x: -4, y: 0, width: 50, height: 17), CGRect(x: 15, y: 12, width: 50, height: 17), CGRect(x: 15, y: 24, width: 50, height: 17)])
        let block = try XCTUnwrap(LoomSelectionShape.blockImage(rects, color: NSColor.red.cgColor, scale: 2, space: LoomRasterSpace.sRGB, outerRadius: 10, innerRadius: 5, flipped: false))
        XCTAssertEqual(block.origin, CGPoint(x: -4, y: 0))
        XCTAssertEqual(block.image.width, 138)
        XCTAssertEqual(block.image.height, 82)
    }

    func testRasterOriginsAndHandedness() throws {
        for flipped in [true, false] {
            let image = try XCTUnwrap(LoomRaster.image(in: lines[0], scale: 2, flipped: flipped) { context in
                context.setFillColor(NSColor.black.cgColor)
                context.fill(CGRect(x: -4, y: 3, width: 5, height: 4))
            })
            let bitmap = NSBitmapImageRep(cgImage: image)
            XCTAssertEqual(bitmap.colorAt(x: 1, y: 1)?.alphaComponent, flipped ? 1 : 0)
            XCTAssertEqual(bitmap.colorAt(x: 1, y: 22)?.alphaComponent, flipped ? 0 : 1)
        }
    }

    func testRejectsOversizeBeforeIntegerConversion() {
        for value in [CGFloat.infinity, .nan, .greatestFiniteMagnitude, 8193, 0, -1] {
            XCTAssertNil(LoomRaster.image(in: CGRect(x: 0, y: 0, width: value, height: 4), scale: 2) { _ in XCTFail() })
        }
    }
}
