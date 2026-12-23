import Foundation
import LoomCore
import LoomGeometry
import XCTest

final class ModalMorphGeometryTests: XCTestCase {
    private final class MockNode {
        let size: CGSize
        let overrideRadius: CGFloat?
        let provided: (CGFloat, UInt)?
        let layerRadius: CGFloat
        let children: [MockNode]

        init(
            size: CGSize,
            overrideRadius: CGFloat? = nil,
            provided: (CGFloat, UInt)? = nil,
            layerRadius: CGFloat = 0,
            children: [MockNode] = []
        ) {
            self.size = size
            self.overrideRadius = overrideRadius
            self.provided = provided
            self.layerRadius = layerRadius
            self.children = children
        }
    }

    func testCGScreenRectFlipsYAgainstPrimaryHeightOrFallback() {
        let rect = CGRect(x: 120, y: 200, width: 80, height: 40)
        XCTAssertEqual(
            LoomModalMorphGeometry.cgScreenRect(nsRect: rect, primaryScreenHeight: 900),
            CGRect(x: 120, y: 660, width: 80, height: 40)
        )
        XCTAssertEqual(
            LoomModalMorphGeometry.cgScreenRect(nsRect: rect, primaryScreenHeight: nil),
            CGRect(x: 120, y: 0, width: 80, height: 40)
        )
    }

    func testSnapshotPixelSizeRoundsAndRejectsZeroDimensions() {
        let scaled = LoomModalMorphGeometry.snapshotPixelSize(boundsSize: CGSize(width: 40.4, height: 20.6), scale: 2)
        XCTAssertEqual(scaled?.width, 81)
        XCTAssertEqual(scaled?.height, 41)
        XCTAssertNil(LoomModalMorphGeometry.snapshotPixelSize(boundsSize: CGSize(width: 0, height: 20), scale: 2))
        XCTAssertNil(LoomModalMorphGeometry.snapshotPixelSize(boundsSize: CGSize(width: 10, height: 0.1), scale: 2))
    }

    func testIsMostlyBlankChecksAlphaThresholdAcrossStridedRows() {
        let side = LoomModalMorphGeometry.blankSampleSide
        let stride = side * 4 + 8
        var pixels = Data(repeating: 0, count: side * stride)
        XCTAssertTrue(LoomModalMorphGeometry.isMostlyBlank(pixels: pixels, width: side, height: side, bytesPerRow: stride))

        pixels[3 * stride + 5 * 4 + 3] = 7
        XCTAssertTrue(LoomModalMorphGeometry.isMostlyBlank(pixels: pixels, width: side, height: side, bytesPerRow: stride))

        pixels[7 * stride + 7 * 4 + 3] = 8
        XCTAssertFalse(LoomModalMorphGeometry.isMostlyBlank(pixels: pixels, width: side, height: side, bytesPerRow: stride))

        XCTAssertFalse(LoomModalMorphGeometry.isMostlyBlank(pixels: Data(repeating: 0, count: 16), width: side, height: side, bytesPerRow: stride))
    }

    func testControlShapePrefersOverrideProviderAndLargestCoveredChild() {
        let all: UInt = 0b1111
        let topOnly: UInt = 0b0011

        let empty = MockNode(size: CGSize(width: 0, height: 40), layerRadius: 10)
        let emptyShape = resolve(empty, all: all)
        XCTAssertEqual(emptyShape.radius, 0)
        XCTAssertEqual(emptyShape.corners, all)

        let smallChild = MockNode(size: CGSize(width: 20, height: 20), layerRadius: 18)
        let coveredChild = MockNode(size: CGSize(width: 36, height: 36), provided: (14, topOnly))
        let root = MockNode(size: CGSize(width: 40, height: 40), layerRadius: 6, children: [smallChild, coveredChild])
        let shape = resolve(root, all: all)
        XCTAssertEqual(shape.radius, 14)
        XCTAssertEqual(shape.corners, topOnly)

        let clampedOverride = MockNode(size: CGSize(width: 30, height: 20), overrideRadius: 50)
        let overrideShape = resolve(clampedOverride, all: all)
        XCTAssertEqual(overrideShape.radius, 10)
        XCTAssertEqual(overrideShape.corners, all)

        let negativeOverride = MockNode(size: CGSize(width: 30, height: 20), overrideRadius: -5)
        XCTAssertEqual(resolve(negativeOverride, all: all).radius, 0)

        let oversizedProvider = MockNode(size: CGSize(width: 24, height: 24), provided: (40, topOnly))
        let clampedProvider = resolve(oversizedProvider, all: all)
        XCTAssertEqual(clampedProvider.radius, 12)
        XCTAssertEqual(clampedProvider.corners, topOnly)
    }

    func testLargestCornerRadiusSkipsLayersThatCoverTooLittle() {
        let small = MockNode(size: CGSize(width: 60, height: 27), layerRadius: 13, children: [MockNode(size: CGSize(width: 40, height: 40), layerRadius: 20)])
        let covering = MockNode(size: CGSize(width: 90, height: 28), layerRadius: 8, children: [MockNode(size: CGSize(width: 28, height: 90), layerRadius: 11)])
        func radius(_ layerRadius: CGFloat, _ children: [MockNode]) -> CGFloat {
            LoomModalMorphGeometry.largestCornerRadius(in: MockNode(size: .zero, layerRadius: layerRadius, children: children), smallestSide: 28,
                                                       cornerRadius: { $0.layerRadius }, boundsSize: { $0.size }, sublayers: { $0.children })
        }
        XCTAssertEqual(radius(6, []), 6)
        XCTAssertEqual(radius(6, [small]), 6)
        XCTAssertEqual(radius(6, [small, covering]), 11)
        XCTAssertEqual(radius(12, [covering]), 12)
    }

    private func resolve(_ root: MockNode, all: UInt) -> (radius: CGFloat, corners: UInt) {
        LoomModalMorphGeometry.controlShape(
            root: root,
            allCorners: all,
            boundsSize: { $0.size },
            overrideRadius: { $0.overrideRadius },
            providedShape: { $0.provided },
            layerCornerRadius: { $0.layerRadius },
            children: { $0.children }
        )
    }
}
