import LoomCore
@testable import LoomUI
import XCTest

final class ThemeStylePlanTests: XCTestCase {
    private func base(
        colors: [String: LoomColor] = ["accent": LoomTheme.rgb(0x2481cc), "text": .black],
        fontSizes: [String: (CGFloat, String)] = ["body": (13, "medium"), "caption": (11, "regular")],
        nativeFonts: [String: LoomFont] = ["body": .systemFont(ofSize: 13), "caption": .systemFont(ofSize: 11)],
        identity: Int = 42,
        isDark: Bool = false,
        colorFilter: LoomColorFilter? = nil,
        fontFamily: LoomFontFamily = .system
    ) -> LoomTheme {
        var theme = LoomTheme(colors: colors, fontSizes: fontSizes, isDark: isDark)
        theme.colorFilter = colorFilter
        theme.fontFamily = fontFamily
        theme.restyle(colors: colors, fontSizes: fontSizes, nativeFonts: nativeFonts, identity: identity)
        return theme
    }

    func testOverridesReplaceColorsAndPreserveWeightWhileClearingOnlyOverriddenNativeFonts() {
        let plan = LoomThemeStyle(colors: ["accent": LoomTheme.rgb(0x168acd), "highlight": LoomTheme.rgb(0xfefefe)], fontSizes: ["body": 15, "extra": 18])
        let filter = LoomColorFilter(saturation: 0.5)
        let original = base(isDark: true, colorFilter: filter, fontFamily: .rounded)
        var result = original
        plan.apply(to: &result)
        XCTAssertEqual(result.colors, ["accent": LoomTheme.rgb(0x168acd), "highlight": LoomTheme.rgb(0xfefefe), "text": .black])
        XCTAssertEqual(result.fontSizes["body"]?.0, 15)
        XCTAssertEqual(result.fontSizes["body"]?.1, "medium")
        XCTAssertEqual(result.fontSizes["extra"]?.0, 18)
        XCTAssertEqual(result.fontSizes["extra"]?.1, "regular")
        XCTAssertEqual(result.fontSizes["caption"]?.0, 11)
        XCTAssertEqual(result.nativeFonts, ["caption": .systemFont(ofSize: 11)])
        XCTAssertTrue(result.isDark)
        XCTAssertEqual(result.colorFilter, filter)
        XCTAssertEqual(result.fontFamily, .rounded)
        XCTAssertEqual(result.identity, LoomTheme.identity(result.colors, result.fontSizes, result.nativeFonts, true, filter, .rounded))
        XCTAssertEqual(original.colors["accent"], LoomTheme.rgb(0x2481cc))
        XCTAssertEqual(original.fontSizes["body"]?.0, 13)
        XCTAssertEqual(original.nativeFonts["body"], .systemFont(ofSize: 13))
    }

    func testEquivalentBaseReusesThePreviousResultAndIdentity() {
        let plan = LoomThemeStyle(fontSizes: ["body": 15])
        var prepared = base(), repeated = base()
        plan.apply(to: &prepared)
        plan.apply(to: &repeated)
        XCTAssertEqual(repeated.identity, prepared.identity)
        XCTAssertEqual(repeated.fontSizes["body"]?.0, prepared.fontSizes["body"]?.0)
        XCTAssertEqual(repeated.nativeFonts, prepared.nativeFonts)
        XCTAssertEqual(plan.computations, 1)
    }

    func testCacheChecksEveryInputAndRetainsOnlyTheLatestBase() {
        let original = base()
        let variants = [
            base(colors: ["accent": LoomTheme.rgb(0x168acd), "text": .black]),
            base(fontSizes: ["body": (14, "medium"), "caption": (11, "regular")]),
            base(fontSizes: ["body": (13, "bold"), "caption": (11, "regular")]),
            base(fontSizes: ["body": (13, "medium")]),
            base(nativeFonts: ["body": .systemFont(ofSize: 13), "caption": .systemFont(ofSize: 12)]),
            base(identity: 43),
            base(isDark: true),
            base(colorFilter: LoomColorFilter(saturation: 0.5)),
            base(fontFamily: .serif),
        ]
        for variant in variants {
            let plan = LoomThemeStyle(colors: ["accent": LoomTheme.rgb(0xaaaaaa)])
            for (index, input) in [original, variant, original].enumerated() {
                var result = input
                plan.apply(to: &result)
                XCTAssertEqual(plan.computations, index + 1)
                XCTAssertEqual(result.identity, LoomTheme.identity(result.colors, input.fontSizes, input.nativeFonts, input.isDark, input.colorFilter, input.fontFamily))
            }
        }
    }
}
