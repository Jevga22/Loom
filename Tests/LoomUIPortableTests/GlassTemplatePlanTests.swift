import XCTest
import LoomGeometry
@testable import LoomUI

final class GlassTemplatePlanTests: XCTestCase {
    func testOnlyChangedUnshapedKeysAskForATemplate() throws {
        let day = LoomGlassKey(dark: false, tint: [])
        let night = LoomGlassKey(dark: true, tint: [])
        let shaped = LoomGlassKey(dark: false, tint: [], shaped: true)
        var requests: [LoomGlassKey] = []
        func clone(_ key: LoomGlassKey) -> [Int]? {
            requests.append(key)
            return key.dark ? nil : [1, 2]
        }

        let first = try XCTUnwrap(LoomGlassTemplatePlan.replacement(for: day, replacing: nil, clone: clone))
        XCTAssertEqual(first.surface, .template)
        XCTAssertEqual(first.layers, [1, 2])
        XCTAssertNil(LoomGlassTemplatePlan.replacement(for: day, replacing: day, clone: clone))
        let path = try XCTUnwrap(LoomGlassTemplatePlan.replacement(for: shaped, replacing: day, clone: clone))
        XCTAssertEqual(path.surface, .rounded)
        XCTAssertTrue(path.layers.isEmpty)
        let missing = try XCTUnwrap(LoomGlassTemplatePlan.replacement(for: night, replacing: shaped, clone: clone))
        XCTAssertEqual(missing.surface, .rounded)
        XCTAssertTrue(missing.layers.isEmpty)
        XCTAssertEqual(requests, [day, night])
    }

    func testOnlyRoundedFallbackClipsAndShowsABorder() {
        let template = LoomGlassTemplatePlan.Surface.template
        let rounded = LoomGlassTemplatePlan.Surface.rounded
        let outline = rounded.withOutline(hasPath: true, hasTint: true)
        XCTAssertEqual(outline, .outline)
        XCTAssertEqual(template.withOutline(hasPath: true, hasTint: true), .template)
        XCTAssertEqual(outline.withOutline(hasPath: true, hasTint: true), .outline)
        XCTAssertEqual(outline.withOutline(hasPath: false, hasTint: true), .rounded)
        XCTAssertEqual(outline.withOutline(hasPath: true, hasTint: false), .rounded)
        XCTAssertTrue(rounded.masksToBounds)
        XCTAssertEqual(rounded.borderWidth, 0.5)
        for surface in [template, outline] {
            XCTAssertFalse(surface.masksToBounds)
            XCTAssertEqual(surface.borderWidth, 0)
        }
    }

    func testTemplateBoundsLayerNamesAndCache() {
        XCTAssertEqual(LoomGlassTemplatePlan.templateBounds, CGRect(x: 0, y: 0, width: 64, height: 64))
        XCTAssertEqual(LoomGlassTemplatePlan.templateCornerRadius, 32)
        XCTAssertTrue(LoomGlassTemplatePlan.matchesTemplateSize(CGRect(x: 0, y: 0, width: 64, height: 64)))
        XCTAssertFalse(LoomGlassTemplatePlan.matchesTemplateSize(CGRect(x: 1, y: 0, width: 64, height: 64)))
        XCTAssertTrue(LoomGlassTemplatePlan.matchesTemplateCornerRadius(32))
        XCTAssertEqual(LoomGlassTemplatePlan.adaptiveAppearanceValue(dark: true), 2)
        XCTAssertEqual(LoomGlassTemplatePlan.adaptiveAppearanceValue(dark: false), 1)
        XCTAssertFalse(LoomGlassTemplatePlan.shouldEvictCache(count: 31))
        XCTAssertTrue(LoomGlassTemplatePlan.shouldEvictCache(count: 32))
        XCTAssertTrue(LoomGlassTemplatePlan.isCustomSDFLayer(className: "NSSDFSDFLayer"))
        XCTAssertFalse(LoomGlassTemplatePlan.isCustomSDFLayer(className: "CASDFLayer"))
        XCTAssertTrue(LoomGlassTemplatePlan.isPortalLayer(className: "NSSDFPortalLayer"))
        XCTAssertFalse(LoomGlassTemplatePlan.isPortalLayer(className: "CALayer"))
    }
}
