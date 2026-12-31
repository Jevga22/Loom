import XCTest
@_spi(LoomDesktop) @testable import LoomUI

final class ShaderInstancePackingTests: XCTestCase {
    func testGridCellsWrapAndKeepAnUnsizedInstanceUnsized() {
        let atlas = LoomShaderAtlas()
        XCTAssertNil(atlas.cell(index: 0, glyph: nil))
        atlas.columns = 4
        atlas.rows = 2
        XCTAssertEqual(atlas.cell(index: 6, glyph: nil), LoomAtlasCell(uv: [0.5, 0.5, 0.25, 0.5], size: (0, 0), offset: (0, 0)))
        XCTAssertEqual(atlas.cell(index: 9, glyph: nil), atlas.cell(index: 1, glyph: nil))
    }

    func testGlyphSizesAndOffsetsAnUnsizedInstance() {
        let glyph = LoomAtlasCell(uv: [0, 0, 0.5, 1], size: (12, 16), offset: (3, -2))
        let atlas = LoomShaderAtlas()
        atlas.glyphCells = ["a": glyph]
        atlas.orderedCells = [glyph]
        XCTAssertEqual(atlas.cell(index: 0, glyph: nil), glyph)
        XCTAssertNil(atlas.cell(index: 1, glyph: nil))
        XCTAssertNil(atlas.cell(index: 0, glyph: "b"))
    }
}
