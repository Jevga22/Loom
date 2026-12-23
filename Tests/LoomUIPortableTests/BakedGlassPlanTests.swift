import XCTest
import LoomGeometry
@testable import LoomUI

final class BakedGlassPlanTests: XCTestCase {
    func testAppearanceAndGeometry() {
        XCTAssertTrue(LoomBakedGlassPlan.isBakedLook("baked"))
        XCTAssertFalse(LoomBakedGlassPlan.isBakedLook("live"))
        XCTAssertFalse(LoomBakedGlassPlan.isBakedLook(nil))
        XCTAssertTrue(LoomBakedGlassPlan.resolvedDark(appearance: "dark", themeIsDark: false))
        XCTAssertFalse(LoomBakedGlassPlan.resolvedDark(appearance: "light", themeIsDark: true))
        XCTAssertTrue(LoomBakedGlassPlan.resolvedDark(appearance: "auto", themeIsDark: true))
        XCTAssertTrue(LoomBakedGlassPlan.resolvedDark(appearance: nil, themeIsDark: true))
        XCTAssertFalse(LoomBakedGlassPlan.resolvedDark(appearance: nil, themeIsDark: false))
        XCTAssertEqual(LoomBakedGlassPlan.shadowAlpha(dark: true), 0.32)
        XCTAssertEqual(LoomBakedGlassPlan.shadowAlpha(dark: false), 0.13)
        let darkBorder = LoomBakedGlassPlan.borderAlphas(dark: true)
        XCTAssertEqual(darkBorder.top, 0.22)
        XCTAssertEqual(darkBorder.bottom, 0.06)
        XCTAssertEqual(darkBorder.rim, 0.08)
        XCTAssertTrue(LoomBakedGlassPlan.shouldClearCache(count: 64))
        XCTAssertFalse(LoomBakedGlassPlan.shouldClearCache(count: 63))
        XCTAssertEqual(LoomBakedGlassPlan.paddedFrame(size: CGSize(width: 40, height: 20), pad: 4), CGRect(x: -4, y: -4, width: 48, height: 28))
    }
}
