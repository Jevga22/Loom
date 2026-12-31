#if LOOM_PORTABLE && !canImport(CoreGraphics)
import Foundation
import LoomApp
import LoomCore
import LoomGeometry
@testable import LoomUI
import XCTest

final class ContextWiringTests: XCTestCase {
    private final class TextStubBackend: LoomTextPictureBackend {
        var origins: [CGPoint] = []
        func image(of picture: LoomVectorPicture) -> LoomPixelImage? { nil }
        func image(of texts: [LoomPlacedText], width: Int, height: Int, scale: CGFloat) -> LoomPixelImage? {
            origins += texts.map(\.origin)
            let pixels = [UInt8](repeating: 255, count: width * height * 4)
            return LoomBitmap.image(pixels, width: width, height: height, bytesPerRow: width * 4, space: LoomRasterSpace.sRGB)
        }
    }

    func testBitmapContextRendersPacketAt1xAnd2x() throws {
        for scale in [1, 2] {
            let context = try XCTUnwrap(LoomRasterSpace.context(width: 8 * scale, height: 4 * scale))
            context.scaleBy(x: CGFloat(scale), y: CGFloat(scale))
            context.clip(to: CGRect(x: 1, y: 0, width: 4, height: 4), cornerRadius: 1)
            context.setFillColor(LoomColor(red: 1, green: 0, blue: 0, alpha: 1))
            context.fill(CGRect(x: 0, y: 0, width: 8, height: 4))
            let grid = try XCTUnwrap(context.makeImage().flatMap { LoomPixelGrid($0) })
            XCTAssertEqual(grid.bytes(0, 0), .zero)
            XCTAssertEqual(grid.bytes(2 * scale, 2 * scale), SIMD4(0, 0, 255, 255))
        }
    }

    func testStateQueriesBetweenDrawsStayExact() throws {
        let backend = TextStubBackend(), previous = LoomPictureBackends.current
        defer { LoomPictureBackends.current = previous }
        LoomPictureBackends.current = backend

        let context = try XCTUnwrap(LoomBitmapContext(width: 32, height: 16))
        XCTAssertEqual(context.ctm, .identity)
        XCTAssertEqual(context.interpolationQuality, .automatic)
        XCTAssertEqual(context.boundingBoxOfClipPath, CGRect(x: 0, y: 0, width: 32, height: 16))

        let tile = try XCTUnwrap(LoomBitmap.image([UInt8](repeating: 255, count: 4 * 4 * 4), width: 4, height: 4, bytesPerRow: 16, space: LoomRasterSpace.sRGB))
        let paragraph = LoomTextKitParagraph(.init("hi", font: LoomFont.systemFont(ofSize: 12), color: .black), width: 20, padding: 0)
        let layout = try XCTUnwrap(paragraph.layout(size: CGSize(width: 20, height: 12)))

        context.saveGState()
        context.translateBy(x: 4, y: 2)
        context.scaleBy(x: 2, y: 2)
        context.interpolationQuality = .high
        context.draw(tile, in: CGRect(x: 0, y: 0, width: 4, height: 4))

        XCTAssertEqual(context.ctm, CGAffineTransform(a: 2, b: 0, c: 0, d: 2, tx: 4, ty: 2))
        XCTAssertEqual(context.interpolationQuality, .high)
        XCTAssertEqual(context.boundingBoxOfClipPath, CGRect(x: -2, y: -1, width: 16, height: 8))

        let path = CGPath(polygon: [CGPoint(x: 1, y: 1), CGPoint(x: 7, y: 1), CGPoint(x: 7, y: 5), CGPoint(x: 1, y: 5)])
        context.addPath(path)
        context.clip(using: .winding)
        XCTAssertEqual(context.boundingBoxOfClipPath, CGRect(x: 1, y: 1, width: 6, height: 4))

        context.addRect(CGRect(x: 2, y: 2, width: 1, height: 1))
        context.fill(CGRect(x: 1, y: 1, width: 2, height: 2))
        context.clip(using: .winding)
        XCTAssertEqual(context.boundingBoxOfClipPath, CGRect(x: 1, y: 1, width: 6, height: 4))

        context.beginTransparencyLayer(auxiliaryInfo: nil)
        context.translateBy(x: 1, y: 1)
        context.clip(to: CGRect(x: 0, y: 0, width: 2, height: 2))
        XCTAssertEqual(context.boundingBoxOfClipPath, CGRect(x: 0, y: 0, width: 2, height: 2))
        context.endTransparencyLayer()
        XCTAssertEqual(context.ctm, CGAffineTransform(a: 2, b: 0, c: 0, d: 2, tx: 4, ty: 2))
        XCTAssertEqual(context.boundingBoxOfClipPath, CGRect(x: 1, y: 1, width: 6, height: 4))

        context.restoreGState()
        XCTAssertEqual(context.ctm, .identity)
        XCTAssertEqual(context.interpolationQuality, .automatic)
        XCTAssertEqual(context.boundingBoxOfClipPath, CGRect(x: 0, y: 0, width: 32, height: 16))

        context.translateBy(x: 0, y: 16)
        context.scaleBy(x: 1, y: -1)
        context.draw(layout, at: CGPoint(x: 3, y: 2), color: .black, in: CGRect(x: 0, y: 0, width: 16, height: 8))
        XCTAssertEqual(backend.origins, [CGPoint(x: 3, y: 2)])
        XCTAssertNotNil(context.makeImage())
    }
}
#endif
