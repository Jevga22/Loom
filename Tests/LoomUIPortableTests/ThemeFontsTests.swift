import XCTest
import LoomCore
@testable import LoomUI

final class ThemeFontsTests: XCTestCase {
    private enum Weight: Int, Comparable {
        case light, regular, semibold, heavy
        static func < (a: Weight, b: Weight) -> Bool { a.rawValue < b.rawValue }
    }

    private func style(_ spec: FontSpec, _ styles: [String: (CGFloat, String)] = LoomThemeFonts.styles) -> [String] {
        let style = LoomThemeFonts.style(for: spec, in: styles)
        return ["\(Double(style.size))", style.weight]
    }

    func testAStyleGivesTheSizeAndWeightThatTheSpecLeavesOut() {
        XCTAssertEqual(style(FontSpec()), ["13.0", "regular"])
        XCTAssertEqual(style(FontSpec(style: "title2")), ["17.0", "semibold"])
        XCTAssertEqual(style(FontSpec(style: "title2", size: 9)), ["9.0", "semibold"])
        XCTAssertEqual(style(FontSpec(style: "title2", weight: "light")), ["17.0", "light"])
        XCTAssertEqual(style(FontSpec(size: 15, weight: "bold")), ["15.0", "bold"])
    }

    func testUnknownStylesFallBackToTheBodyOfTheTheme() {
        XCTAssertEqual(style(FontSpec(style: "poster"), ["body": (14, "medium")]), ["14.0", "medium"])
        XCTAssertEqual(style(FontSpec(style: "poster"), [:]), ["13.0", "regular"])
    }

    func testSizesStayBetweenOneAndTwoHundredPoints() {
        XCTAssertEqual(style(FontSpec(size: 0)), ["1.0", "regular"])
        XCTAssertEqual(style(FontSpec(size: -.infinity)), ["1.0", "regular"])
        XCTAssertEqual(style(FontSpec(size: 200.5)), ["200.0", "regular"])
        XCTAssertEqual(style(FontSpec(), ["body": (900, "regular")]), ["200.0", "regular"])
    }

    func testDigitsWinOverMonospacedAndTheHostFont() {
        XCTAssertEqual(LoomThemeFonts.source(of: FontSpec(monospaced: true, digits: true, design: 5)), .digits)
        XCTAssertEqual(LoomThemeFonts.source(of: FontSpec(monospaced: true, design: 5)), .monospaced)
        XCTAssertEqual(LoomThemeFonts.source(of: FontSpec(monospaced: false, digits: false, design: 5)), .host)
        XCTAssertEqual(LoomThemeFonts.source(of: FontSpec(design: 3)), .family)
        XCTAssertEqual(LoomThemeFonts.source(of: FontSpec()), .family)
    }

    func testTheHostFontIsNotADesign() {
        XCTAssertNil(LoomThemeFonts.design(of: FontSpec()))
        XCTAssertNil(LoomThemeFonts.design(of: FontSpec(design: FontSpec.designCode("app"))))
        XCTAssertEqual(LoomThemeFonts.design(of: FontSpec(design: FontSpec.designCode("serif"))), "serif")
    }

    func testHostFontsMatchTheirStyleWeightAndSize() {
        let fonts = ["body": 13, "body.semibold": 14, "caption": 11]
        func pick(_ spec: FontSpec) -> Int? { LoomThemeFonts.native(for: spec, in: fonts) { CGFloat($0) } }
        XCTAssertEqual(pick(FontSpec(style: "body")), 13)
        XCTAssertEqual(pick(FontSpec(style: "body", size: 13)), 13)
        XCTAssertNil(pick(FontSpec(style: "body", size: 15)))
        XCTAssertEqual(pick(FontSpec(style: "body", weight: "semibold")), 14)
        XCTAssertEqual(pick(FontSpec(style: "body", size: 13, weight: "semibold")), 13, "a variant of another size leaves the plain style")
        XCTAssertEqual(pick(FontSpec(style: "caption", weight: "semibold")), 11)
        XCTAssertNil(pick(FontSpec(style: "title")))
        XCTAssertNil(pick(FontSpec(weight: "semibold")))
    }

    func testChangedGlyphsNeverUseHostFonts() {
        func pick(_ spec: FontSpec) -> Int? { LoomThemeFonts.native(for: spec, in: ["body": 13]) { CGFloat($0) } }
        XCTAssertNil(pick(FontSpec(style: "body", digits: true)))
        XCTAssertNil(pick(FontSpec(style: "body", monospaced: true)))
        XCTAssertNil(pick(FontSpec(style: "body", design: FontSpec.designCode("rounded"))))
        XCTAssertNil(pick(FontSpec(style: "body", features: "tnum")))
        XCTAssertEqual(pick(FontSpec(style: "body", monospaced: false, digits: false, design: FontSpec.designCode("default"))), 13)
    }

    func testFaceNamesUseTheHeaviestStyleThatIsNotTooHeavy() {
        let styles: [(Weight, String)] = [(.light, ""), (.semibold, "Bold")]
        func name(_ weight: Weight, italic: Bool = false) -> String { LoomThemeFonts.faceName("Courier", styles: styles, weight: weight, italic: italic) }
        XCTAssertEqual(name(.regular), "Courier")
        XCTAssertEqual(name(.semibold), "Courier-Bold")
        XCTAssertEqual(name(.heavy), "Courier-Bold")
        XCTAssertEqual(name(.regular, italic: true), "Courier-Italic")
        XCTAssertEqual(name(.heavy, italic: true), "Courier-BoldItalic")
    }

    func testAFamilyWithoutALightEnoughStyleUsesItsRegularFace() {
        let styles: [(Weight, String)] = [(.semibold, "Bold")]
        XCTAssertEqual(LoomThemeFonts.faceName("Avenir", styles: styles, weight: .light, italic: false), "Avenir-Regular")
        XCTAssertEqual(LoomThemeFonts.faceName("Avenir", styles: styles, weight: .light, italic: true), "Avenir-Italic")
    }
}
