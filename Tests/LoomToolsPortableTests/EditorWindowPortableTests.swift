import LoomCore
@testable import LoomTools
import XCTest

final class EditorWindowPortableTests: XCTestCase {
    func testLiteralPrefixTruncatesListsAndSortedRecords() {
        XCTAssertEqual(Value.list([.string("alpha"), .int(2)]).literalPrefix(12), "[\"alpha\", 2]")
        XCTAssertEqual(Value.list([.string("alpha"), .int(2)]).literalPrefix(5), "[\"alp")
        XCTAssertEqual(Value.record(["b": .int(2), "a": .string("x")]).literalPrefix(14), "[\"a\": \"x\", \"b\"")
        XCTAssertEqual(Value.int(42).literalPrefix(0), "")
    }

    func testHexParsingAndFormattingMatchEditorRules() {
        XCTAssertEqual(EditorDesignPalette.parseHex("#12AB34"), EditorDesignPalette.ColorValue(0x12AB34, alpha: 1))
        let alpha = EditorDesignPalette.parseHex("#12AB3480")
        XCTAssertEqual(alpha?.hex, 0x12AB34)
        XCTAssertEqual(alpha?.alpha ?? -1, 128.0 / 255.0, accuracy: 1e-6)
        XCTAssertNil(EditorDesignPalette.parseHex("12AB34"))
        XCTAssertNil(EditorDesignPalette.parseHex("#1234"))
        XCTAssertNil(EditorDesignPalette.parseHex("#ZZZZZZ"))

        XCTAssertEqual(EditorDesignPalette.formatHex(red: 1, green: 0, blue: 0.5, alpha: 1), "#FF0080")
        XCTAssertEqual(EditorDesignPalette.formatHex(red: 1, green: 0, blue: 0.5, alpha: 0.996), "#FF0080")
        XCTAssertEqual(EditorDesignPalette.formatHex(red: 1, green: 0, blue: 0.5, alpha: 0.5), "#FF0080 (50%)")
        XCTAssertEqual(EditorDesignPalette.formatHex(red: -0.2, green: 1.5, blue: 0, alpha: 1), "#00FF00")
    }

    func testChromePaletteContainsLightAndDarkTokens() {
        let dark = EditorDesignPalette.chromeColors(dark: true)
        let light = EditorDesignPalette.chromeColors(dark: false)
        XCTAssertEqual(dark.count, 33)
        XCTAssertEqual(light.count, 33)
        XCTAssertEqual(dark["background"], EditorDesignPalette.chromeBackground(dark: true))
        XCTAssertEqual(light["background"], EditorDesignPalette.chromeBackground(dark: false))
        XCTAssertEqual(dark["accent"], EditorDesignPalette.accent(dark: true))
        XCTAssertEqual(light["accent"], EditorDesignPalette.accent(dark: false))
    }
}
