import XCTest
import LoomCore
@testable import LoomUI

final class MetalSegmentedPolicyTests: XCTestCase {
    func testEveryPlatterComesFromTheSharedControlScenes() throws {
        for size in MetalGlassSegmentSize.allCases {
            for dark in [false, true] {
                for key in [false, true] {
                    let scene = try XCTUnwrap(MetalGlassControlScenes.platter(size, dark: dark, key: key))
                    XCTAssertEqual(scene.name, "segmented_toolbar_\(size.rawValue)_3seg_\(dark ? "dark" : "light")_\(key ? "key" : "nonkey")")
                    let rim = try XCTUnwrap(scene.rim)
                    XCTAssertEqual([rim.opacity, rim.keyColor[3], rim.fillColor[3]], key ? [1, 1, 1] : [0, 0, 0], scene.name)
                    XCTAssertEqual(scene.elements.map { $0.frame }, [[0, 0] + scene.canvas], scene.name)
                }
            }
        }
    }

    func testLabelRasterCoversThePaddedTextOnWholePixels() throws {
        let place = try XCTUnwrap(LoomGlassLabelPlacement("Day", advance: 23.5, origin: CGPoint(x: 10.3, y: 20.75), scale: 2, light: false))
        XCTAssertEqual([place.width, place.height], [57, 40])
        XCTAssertEqual(place.rect, CGRect(x: 8, y: 6.5, width: 28.5, height: 20))
        XCTAssertEqual(place.baseline.x, 4.6, accuracy: 1e-9)
        XCTAssertEqual(place.baseline.y, 11.5, accuracy: 1e-9)
        let moved = LoomGlassLabelPlacement("Day", advance: 23.5, origin: CGPoint(x: 60.3, y: 20.75), scale: 2, light: false)
        XCTAssertEqual(moved?.key, place.key)
        XCTAssertNotEqual(LoomGlassLabelPlacement("Day", advance: 23.5, origin: CGPoint(x: 10.3, y: 20.75), scale: 2, light: true)?.key, place.key)
        XCTAssertNil(LoomGlassLabelPlacement("Day", advance: 5000, origin: .zero, scale: 2, light: false))
    }
}
