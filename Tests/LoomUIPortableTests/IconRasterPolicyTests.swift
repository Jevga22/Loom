import XCTest
@testable import LoomUI
import LoomCore
import LoomGeometry

final class IconRasterPolicyTests: XCTestCase {
    func testSolidColorDetection() {
        var empty = VectorContent()
        empty.nodes = []
        XCTAssertEqual(LoomIconRasterPolicy.solidColor(empty), 0x0000_00ff)

        var single = VectorNode()
        single.fill = .color(0x1122_33ff)
        var singleContent = VectorContent()
        singleContent.nodes = [single]
        XCTAssertEqual(LoomIconRasterPolicy.solidColor(singleContent), 0x1122_33ff)

        var second = VectorNode()
        second.fill = .color(0x4455_66ff)
        var mixedContent = VectorContent()
        mixedContent.nodes = [single, second]
        XCTAssertNil(LoomIconRasterPolicy.solidColor(mixedContent))

        var transparent = VectorNode()
        transparent.fill = .color(0x4455_6600)
        var withTransparent = VectorContent()
        withTransparent.nodes = [single, transparent]
        XCTAssertEqual(LoomIconRasterPolicy.solidColor(withTransparent), 0x1122_33ff)

        var currentNode = VectorNode()
        currentNode.fill = .current
        var currentContent = VectorContent()
        currentContent.nodes = [currentNode]
        XCTAssertEqual(LoomIconRasterPolicy.solidColor(currentContent), 0x0000_00ff)
    }

    func testPixelSizeBoundsAndRounding() {
        let rounded = LoomIconRasterPolicy.pixelSize(size: CGSize(width: 10.2, height: 5.1), scale: 2)
        XCTAssertEqual(rounded?.width, 21)
        XCTAssertEqual(rounded?.height, 11)
        XCTAssertNil(LoomIconRasterPolicy.pixelSize(size: CGSize(width: 0, height: 10), scale: 2))
        XCTAssertNil(LoomIconRasterPolicy.pixelSize(size: CGSize(width: 10, height: 10), scale: 0))
        XCTAssertNil(LoomIconRasterPolicy.pixelSize(size: CGSize(width: 10, height: 10), scale: 9))
        XCTAssertNil(LoomIconRasterPolicy.pixelSize(size: CGSize(width: 2049, height: 10), scale: 2))
    }

    func testDensityFollowsTheStrongerAxisOfTheDevice() {
        let icon = CGSize(width: 10, height: 8), natural = CGRect(origin: .zero, size: icon)
        func density(_ a: CGFloat, _ b: CGFloat, _ c: CGFloat, _ d: CGFloat, in rect: CGRect? = nil, size: CGSize? = nil) -> CGFloat {
            LoomIconRasterPolicy.density(CGAffineTransform(a: a, b: b, c: c, d: d, tx: 40, ty: -7), drawing: size ?? icon, in: rect ?? natural)
        }
        XCTAssertEqual(density(1, 0, 0, 1), 1)
        XCTAssertEqual(density(2, 0, 0, -2), 2)
        XCTAssertEqual(density(1, 0, 0, 3), 3)
        XCTAssertEqual(density(0, 2, -2, 0), 2, "a quarter turn keeps the density")
        XCTAssertEqual(density(3, 4, 0, 1), 5)
        XCTAssertEqual(density(1, 0, 0, 1, in: CGRect(x: 5, y: 5, width: 10, height: 24)), 3, "a stretched icon needs its longer side")
        XCTAssertEqual(density(2, 0, 0, 2, in: CGRect(x: 0, y: 0, width: 5, height: 4)), 1)
        XCTAssertEqual(density(2, 0, 0, 2, in: .zero), 2)
        XCTAssertEqual(density(2, 0, 0, 2, size: CGSize(width: 0, height: 8)), 2)
    }

    func testOnlyTheScalesTheDeviceNeedsAreDrawn() {
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: nil), 1...2)
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: 1), 1...1)
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: 0.5), 1...1)
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: 1.01), 2...2)
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: 3), 2...2)
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: .nan), 1...1)
    }
}
