import XCTest
@testable import LoomUI

final class ThemeIdentityTests: XCTestCase {
    private final class Icons {}

    private struct Theme: LoomThemePalette {
        var colors: [String: [CGFloat]] = ["text": [0, 0, 0, 1], "accent": [0, 0.5, 1, 1]]
        var fontSizes: LoomThemeIdentity.FontSizes = ["body": (13, "regular"), "title": (20, "semibold")]
        var nativeFonts: [String: Int] = [:]
        var isDark = false
        var colorFilter: LoomColorFilter?
        var family: String?
        var symbolsOnly = false
        var imageScale: CGFloat?
        var icons: Icons?
        var compactSegmentStyle: Int?

        var identity: Int {
            LoomThemeIdentity.hash(colors: colors, fontSizes: fontSizes, nativeFonts: nativeFonts, isDark: isDark, filter: colorFilter, family: family) { ($0.count, $0) }
        }

        func sameFonts(_ other: Theme) -> Bool {
            nativeFonts == other.nativeFonts && family == other.family && LoomThemeIdentity.sameSizes(fontSizes, other.fontSizes)
        }

        func with(_ change: (inout Theme) -> Void) -> Theme {
            var copy = self
            change(&copy)
            return copy
        }
    }

    func testTheIdentityDoesNotDependOnTheOrderOfColorsAndFonts() {
        var reordered = Theme(colors: [:], fontSizes: [:])
        for index in 0..<40 { reordered.colors["extra\(index)"] = [1] }
        reordered.colors["accent"] = [0, 0.5, 1, 1]
        reordered.colors["text"] = [0, 0, 0, 1]
        for index in 0..<40 { reordered.colors["extra\(index)"] = nil }
        reordered.fontSizes["title"] = (20, "semibold")
        reordered.fontSizes["body"] = (13, "regular")
        XCTAssertEqual(reordered.identity, Theme().identity)
        XCTAssertTrue(reordered.looksLike(Theme()))
    }

    func testEveryInputChangesTheIdentity() {
        let base = Theme()
        let changed = [
            base.with { $0.colors["text"] = [0, 0, 0, 0.5] }, base.with { $0.colors["text"] = nil },
            base.with { $0.colors = ["text": [0, 0.5, 1, 1], "accent": [0, 0, 0, 1]] },
            base.with { $0.fontSizes["body"] = (14, "regular") }, base.with { $0.fontSizes["body"] = (13, "bold") },
            base.with { $0.nativeFonts["body"] = 1 }, base.with { $0.isDark = true },
            base.with { $0.colorFilter = LoomColorFilter(saturation: 0.5) }, base.with { $0.family = "host" },
        ]
        XCTAssertEqual(Set(changed.map(\.identity) + [base.identity]).count, changed.count + 1)
        for theme in changed { XCTAssertFalse(theme.looksLike(base)) }
    }

    func testThemesWithTheSameIdentityStillDifferByScaleSymbolsIconsAndSegments() {
        let icons = Icons(), base = Theme(icons: icons)
        let changed = [base.with { $0.symbolsOnly = true }, base.with { $0.imageScale = 2 }, base.with { $0.icons = Icons() }, base.with { $0.compactSegmentStyle = 1 }]
        for theme in changed {
            XCTAssertEqual(theme.identity, base.identity)
            XCTAssertFalse(theme.looksLike(base))
        }
        XCTAssertTrue(base.looksLike(Theme(icons: icons)))
    }

    func testFontSizesCompareSizeWeightAndNames() {
        let sizes: LoomThemeIdentity.FontSizes = ["body": (13, "regular")]
        XCTAssertTrue(LoomThemeIdentity.sameSizes(sizes, ["body": (13, "regular")]))
        XCTAssertFalse(LoomThemeIdentity.sameSizes(sizes, ["body": (13, "bold")]))
        XCTAssertFalse(LoomThemeIdentity.sameSizes(sizes, ["title": (13, "regular")]))
        XCTAssertFalse(LoomThemeIdentity.sameSizes(sizes, [:]))
        XCTAssertFalse(LoomThemeIdentity.sameSizes([:], sizes))
    }
}
