import LoomCore
@testable import LoomUI
import XCTest

final class BakedGlassPolicyTests: XCTestCase {
    func testComponentsAndRoundedFill() {
        XCTAssertEqual(LoomBakedGlassKey.srgb([0.25, 0.5]), [0.25, 0.25, 0.25, 0.5])
        XCTAssertEqual(LoomBakedGlassKey.srgb([0, 1, 0]), [1, 1, 1, 1])
        XCTAssertEqual(LoomBakedGlassKey.srgb(nil), [1, 1, 1, 1])
        XCTAssertEqual(LoomBakedGlassKey.mix([1, 0, 0, 0.5], dark: false), [1, CGFloat(128) / 255, CGFloat(128) / 255, CGFloat(247) / 255])
        XCTAssertEqual(LoomBakedGlassKey.mix([0, 0], dark: true), [CGFloat(43) / 255, CGFloat(43) / 255, CGFloat(46) / 255, CGFloat(240) / 255])
        XCTAssertEqual(LoomBakedGlassKey.darkFill(alpha: 0.5), [0, 0, 0, CGFloat(107) / 255])
    }

    func testFillKeysAndNineSlice() {
        let a = LoomBakedFillKey(tint: nil, tintAlpha: 0.1, dark: false, card: [CGFloat(1), 1])
        let b = LoomBakedFillKey(tint: nil, tintAlpha: 0.2, dark: false, card: a.card)
        XCTAssertEqual(Set([a, a, b]).count, 2)
        let radius = LoomBakedGlassKey.radius(20, in: CGSize(width: 16, height: 80))
        let key = LoomBakedGlassKey(dark: false, fill: [], radius: radius, scale: 1.5, shadow: true, border: false)
        XCTAssertEqual(key.side, 33)
        XCTAssertEqual(key.pixelSize, 50)
        XCTAssertEqual(key.rect, CGRect(x: 8, y: 8, width: 17, height: 17))
        XCTAssertEqual(key.contentsCenter, CGRect(x: 16.0 / 33, y: 16.0 / 33, width: 1.0 / 33, height: 1.0 / 33))
    }
}
