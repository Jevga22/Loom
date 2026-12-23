import XCTest
@testable import LoomCore
@testable import LoomUI

final class GlassSpecParkingPolicyTests: XCTestCase {
    func testSpecAndTint() {
        let custom = LoomGlassSpecPolicy(["appearance": "chrome", "customTint": true, "tint": "card", "tintAlpha": 0.6,
                                         "shadow": false, "border": .null, "forceBlur": true],
                                        cornerRadius: 0, backgroundLightness: LoomGlassSpecPolicy.lightness([1, 0, 0]))
        XCTAssertEqual(custom.appearance, "dark")
        XCTAssertEqual(custom.radius, 16)
        XCTAssertTrue(custom.customTint && custom.border && custom.forceBlur)
        XCTAssertFalse(custom.shadow)
        XCTAssertEqual(custom.tintAlpha, 0.6)
        XCTAssertNil(custom.colorAlpha)
        let plain = LoomGlassSpecPolicy(["radius": 4, "cornerRadius": 5, "appearance": "chrome", "tint": "card", "tintAlpha": 0.7],
                                       cornerRadius: 6, backgroundLightness: 0.5)
        XCTAssertEqual(plain.appearance, "light")
        XCTAssertEqual(plain.radius, 4)
        XCTAssertEqual(plain.colorAlpha, 0.7)
        XCTAssertEqual(plain.tintAlpha, 0.3)
        XCTAssertEqual(LoomGlassSpecPolicy.glassTint([-1, 0.5, 2]), .srgb(0, 0.5, 1, 1))
        XCTAssertEqual(LoomGlassSpecPolicy.glassTint([1, 0, 0, 0.2]), .srgb(1, 0, 0, 0.2))
        XCTAssertEqual(LoomGlassSpecPolicy.glassTint("card"), .themed(.token("card"), defaultToken: "card"))
    }

    func testScrollAndParkingThresholds() {
        typealias Policy = LoomHostedGlassParkingPolicy
        let scroll = Element(node: 0, kind: .scroll, scope: .empty)
        let child = Element(node: 1, kind: .vstack, scope: .empty)
        scroll.frame = CGRect(x: 0, y: 0, width: 100, height: 100)
        child.frame = CGRect(x: 0, y: 130, width: 10, height: 10)
        XCTAssertNil(Policy.hostedGlassNear(child, margin: 0))
        child.parent = scroll
        XCTAssertEqual(Policy.hostedGlassNear(child, margin: 10), false)
        XCTAssertTrue(Policy.parksHostedGlass(frame: child.frame, visible: scroll.frame, hosted: false, keep: 40, attach: 10))
        XCTAssertFalse(Policy.parksHostedGlass(frame: child.frame, visible: scroll.frame, hosted: true, keep: 40, attach: 10))
        var offsets = [ObjectIdentifier: CGPoint]()
        var travel: CGFloat = 0
        Policy.noteHostedGlassScroll(scroll, scrolls: &offsets, travel: &travel)
        XCTAssertEqual(travel, .greatestFiniteMagnitude)
        travel = 0
        scroll.scrollOffset = CGPoint(x: -5, y: 35)
        Policy.noteHostedGlassScroll(scroll, scrolls: &offsets, travel: &travel)
        XCTAssertEqual(travel, 40)
        XCTAssertEqual(Policy.hostedGlassNear(child, margin: 0), true)
        XCTAssertTrue(Policy.shouldUpdate(visible: scroll.frame, lastChecked: scroll.frame, travel: travel, step: 40))
        XCTAssertFalse(Policy.shouldUpdate(visible: scroll.frame, lastChecked: scroll.frame, travel: 39, step: 40))
        XCTAssertFalse(Policy.shouldRecycle(poolCount: 16))
    }
}
