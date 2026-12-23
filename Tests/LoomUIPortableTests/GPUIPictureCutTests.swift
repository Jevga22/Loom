#if DEBUG || os(Linux) || os(Windows)
import XCTest
@testable import LoomUI

final class GPUIPictureCutTests: XCTestCase {
    private func rect(_ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat) -> CGRect { CGRect(x: x, y: y, width: width, height: height) }

    func testAPartIsMeasuredFromTheTopAndHasASizeInPoints() throws {
        let pixels = CGSize(width: 80, height: 40)
        let flipped = try XCTUnwrap(GPUIPicturePart(rect(0, 0, 1, 0.25), of: pixels, scale: 2, flipped: true))
        XCTAssertEqual(flipped.source, rect(0, 0, 1, 0.25))
        XCTAssertEqual(flipped.natural, CGSize(width: 40, height: 5))
        let upright = try XCTUnwrap(GPUIPicturePart(rect(0.5, 0, 0.5, 0.25), of: pixels, scale: 2, flipped: false))
        XCTAssertEqual(upright.source, rect(0.5, 0.75, 0.5, 0.25))
        XCTAssertEqual(upright.natural, CGSize(width: 20, height: 5))
        XCTAssertEqual(GPUIPicturePart(GPUIPicturePart.whole, of: pixels, scale: 1, flipped: false)?.source, GPUIPicturePart.whole)
        XCTAssertEqual(GPUIPicturePart(GPUIPicturePart.whole, of: pixels, scale: 0, flipped: true)?.natural, CGSize(width: 8000, height: 4000))
        XCTAssertNil(GPUIPicturePart(rect(0, 0, 0, 1), of: pixels, scale: 1, flipped: true))
        XCTAssertNil(GPUIPicturePart(GPUIPicturePart.whole, of: CGSize(width: 80, height: 0), scale: 1, flipped: true))
    }

    func testAPictureThatFillsItsTargetIsNotCut() throws {
        let target = rect(10, 20, 40, 30), part = rect(0.25, 0, 0.5, 1)
        let cut = try XCTUnwrap(GPUIPictureCut(part, at: target))
        XCTAssertEqual(cut.limits, target)
        XCTAssertEqual(cut.source, part)
        XCTAssertFalse(cut.leavesGap(in: target))
    }

    func testAPartBeyondThePictureEndsWhereThePictureEnds() throws {
        let cut = try XCTUnwrap(GPUIPictureCut(rect(-0.5, 0.5, 2, 1), at: rect(0, 0, 40, 40)))
        XCTAssertEqual(cut.limits, rect(10, 0, 20, 20))
        XCTAssertEqual(cut.source, rect(0, 0.5, 1, 0.5))
        XCTAssertNil(GPUIPictureCut(rect(1, 0, 1, 1), at: rect(0, 0, 40, 40)))
        XCTAssertNil(GPUIPictureCut(rect(2, 0, 1, 1), at: rect(0, 0, 40, 40)))
    }

    func testAFrameCutsThePictureAndItsSource() throws {
        let frame = rect(0, 0, 40, 40)
        let filled = try XCTUnwrap(GPUIPictureCut(GPUIPicturePart.whole, at: rect(-20, 0, 80, 40), within: frame))
        XCTAssertEqual(filled.limits, frame)
        XCTAssertEqual(filled.source, rect(0.25, 0, 0.5, 1))
        XCTAssertFalse(filled.leavesGap(in: frame))
        let low = try XCTUnwrap(GPUIPictureCut(GPUIPicturePart.whole, at: rect(0, -20, 40, 80), within: frame))
        XCTAssertEqual(low.source, rect(0, 0.25, 1, 0.5))
        XCTAssertNil(GPUIPictureCut(GPUIPicturePart.whole, at: rect(50, 0, 20, 40), within: frame))
        XCTAssertNil(GPUIPictureCut(GPUIPicturePart.whole, at: rect(40, 0, 20, 40), within: frame))
    }

    func testAGapOnAnySideIsNoticedOnlyAboveAHundredth() throws {
        let frame = rect(0, 0, 40, 40)
        for target in [rect(0.02, 0, 39.98, 40), rect(0, 0, 39.98, 40), rect(0, 0.02, 40, 39.98), rect(0, 0, 40, 39.98)] {
            XCTAssertTrue(try XCTUnwrap(GPUIPictureCut(GPUIPicturePart.whole, at: target, within: frame)).leavesGap(in: frame), "\(target)")
        }
        XCTAssertFalse(try XCTUnwrap(GPUIPictureCut(GPUIPicturePart.whole, at: rect(0.005, 0.005, 39.99, 39.99), within: frame)).leavesGap(in: frame))
    }

    private func slices(_ part: CGRect = GPUIPicturePart.whole, pixels: CGFloat = 20, density: CGFloat = 1, center: CGRect, in frame: CGRect,
                        scale: CGSize = CGSize(width: 1, height: 1), device: CGFloat = 1) throws -> [[(target: CGRect, source: CGRect)?]] {
        let size = CGSize(width: pixels, height: pixels)
        let slices = GPUIPictureSlices(try XCTUnwrap(GPUIPicturePart(part, of: size, scale: density, flipped: true)), of: size, center: center, in: frame,
                                       scale: scale, device: device)
        return (0 ..< 3).map { row in (0 ..< 3).map { column in slices.target(row: row, column: column).map { ($0, slices.source(row: row, column: column)) } } }
    }

    func testCornersKeepTheirSizeAndTheRestStretches() throws {
        let found = try slices(density: 2, center: rect(0.4, 0.4, 0.2, 0.2), in: rect(10, 10, 60, 40), device: 2)
        XCTAssertEqual(found.flatMap { $0 }.compactMap { $0 }.count, 9)
        XCTAssertEqual(found[0][0]?.target, rect(10, 10, 4, 4))
        XCTAssertEqual(found[0][1]?.target, rect(14, 10, 52, 4))
        XCTAssertEqual(found[1][2]?.target, rect(66, 14, 4, 32))
        XCTAssertEqual(found[2][2]?.target, rect(66, 46, 4, 4))
        XCTAssertEqual(found[0][0]?.source, rect(0, 0, 0.4, 0.4))
        XCTAssertEqual(try XCTUnwrap(found[1][1]).source.minX, 0.4, accuracy: 1e-12)
        XCTAssertEqual(try XCTUnwrap(found[1][1]).source.width, 0.2, accuracy: 1e-12)
        XCTAssertEqual(try XCTUnwrap(found[2][2]).source.maxY, 1, accuracy: 1e-12)
    }

    func testEachAxisUsesItsOwnScale() throws {
        let found = try slices(center: rect(0.25, 0.1, 0.5, 0.8), in: rect(0, 0, 100, 100), scale: CGSize(width: 2, height: 3))
        XCTAssertEqual(found[0][0]?.target, rect(0, 0, 10, 6))
        XCTAssertEqual(found[2][2]?.target, rect(90, 94, 10, 6))
    }

    func testCornersShrinkTogetherWhenTheFrameIsTooSmall() throws {
        let found = try slices(center: rect(0.5, 0.25, 0, 0.5), in: rect(0, 0, 8, 5), device: 4)
        XCTAssertEqual(found[0][0]?.target, rect(0, 0, 4, 2.5))
        XCTAssertNil(found[0][1])
        XCTAssertEqual(found[0][2]?.target, rect(4, 0, 4, 2.5))
        XCTAssertNil(found[1][0])
        XCTAssertEqual(found[2][0]?.target, rect(0, 2.5, 4, 2.5))
    }

    func testInnerEdgesSnapToDevicePixelsAndOuterEdgesStay() throws {
        let found = try slices(center: rect(0.33, 0.33, 0.34, 0.34), in: rect(0.3, 0.3, 50, 50), device: 2)
        let first = try XCTUnwrap(found[0][0]).target, last = try XCTUnwrap(found[2][2]).target
        XCTAssertEqual(first.minX, 0.3)
        XCTAssertEqual(first.maxX, 7, accuracy: 1e-12)
        XCTAssertEqual(last.minX, 43.5)
        XCTAssertEqual(last.maxX, 50.3, accuracy: 1e-12)
    }

    func testAPartOfAPictureIsSlicedWithinThatPartAndNeverThinnerThanAPixel() throws {
        let found = try slices(rect(0.5, 0, 0.5, 1), center: rect(0.5, 0.5, 0, 0), in: rect(0, 0, 40, 40))
        XCTAssertEqual(found[0][0]?.source, rect(0.5, 0, 0.25, 0.5))
        let thin = try XCTUnwrap(found[1][1]).source
        XCTAssertEqual(thin, rect(0.75, 0.5, 0.05, 0.05))
        let edge = try slices(center: rect(1, 1, 0, 0), in: rect(0, 0, 40, 40))
        XCTAssertEqual(try XCTUnwrap(edge[1][1]).source, rect(0.95, 0.95, 0.05, 0.05))
        XCTAssertNil(edge[2][2])
    }

    func testACenterTurnedInsideOutLeavesItsRowOut() throws {
        let found = try slices(center: CGRect(x: 0.2, y: 1.2, width: 0.6, height: 0), in: rect(0, 0, 100, 100))
        XCTAssertNil(found[2][0])
        XCTAssertNotNil(found[0][0])
    }
}
#endif
