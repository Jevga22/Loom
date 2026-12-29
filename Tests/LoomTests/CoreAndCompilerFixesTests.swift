import Foundation
import LoomGeometry
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class CoreAndCompilerFixesTests: XCTestCase {
    func testSVGEmAndExLengthsFollowFontSize() throws {
        let icon = try LoomSVG.compile("""
        <svg font-size="24" width="1em" height="1em" viewBox="0 0 24 24">
          <path d="M4 4h16v16H4z"/>
        </svg>
        """).vector.content
        XCTAssertEqual(icon.width, 24)
        XCTAssertEqual(icon.height, 24)

        let nested = try LoomSVG.compile("""
        <svg viewBox="0 0 100 100">
          <defs>
            <linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="2em" y2="1ex">
              <stop offset="0" stop-color="red"/>
              <stop offset="1" stop-color="blue"/>
            </linearGradient>
          </defs>
          <g font-size="10">
            <rect width="2em" height="1em" fill="url(#g)" stroke="black" stroke-width="0.5em" stroke-dasharray="1em 0.5em" stroke-dashoffset="0.2ex"/>
          </g>
        </svg>
        """).vector.content
        XCTAssertEqual(nested.nodes.count, 1)
        let rect = nested.nodes[0]
        let rectPoints = Array(nested.points[Int(rect.pointStart)..<Int(rect.pointStart) + 8])
        XCTAssertEqual(rectPoints, [0, 0, 20, 0, 20, 10, 0, 10])
        XCTAssertEqual(rect.strokeWidth, 5)
        XCTAssertEqual(Array(nested.dashes[Int(rect.dashStart)..<Int(rect.dashStart + rect.dashCount)]), [10, 5])
        XCTAssertEqual(rect.dashOffset, 1)
        XCTAssertEqual(nested.gradients.count, 1)
        XCTAssertEqual(nested.gradients[0].coords, [0, 0, 20, 5])

        let styled = try LoomSVG.compile("""
        <svg width="1em" height="1em" viewBox="0 0 20 20">
          <style>svg { font-size: 20px; } rect { font-size: 12px; }</style>
          <rect width="2em" height="1rem"/>
        </svg>
        """).vector.content
        XCTAssertEqual(styled.width, 20)
        XCTAssertEqual(styled.height, 20)
        let styledRect = styled.nodes[0]
        XCTAssertEqual(Array(styled.points[Int(styledRect.pointStart)..<Int(styledRect.pointStart) + 8]), [0, 0, 24, 0, 24, 20, 0, 20])
    }

    func testGlyphCaretRules() {
        XCTAssertTrue(LoomGlyphCaretRules.isPlain(0x41))
        XCTAssertTrue(LoomGlyphCaretRules.isPlain(0x20))
        XCTAssertTrue(LoomGlyphCaretRules.isPlain(0x410))
        XCTAssertTrue(LoomGlyphCaretRules.isPlain(0x2014))
        XCTAssertFalse(LoomGlyphCaretRules.isPlain(0x0A))
        XCTAssertFalse(LoomGlyphCaretRules.isPlain(0xAD))
        XCTAssertFalse(LoomGlyphCaretRules.isPlain(0x0627))
        XCTAssertFalse(LoomGlyphCaretRules.isPlain(0xD83D))

        let emoji = "a😀" as NSString
        XCTAssertTrue(LoomGlyphCaretRules.startsVisibleCharacter(in: emoji, at: 1))
        XCTAssertFalse(LoomGlyphCaretRules.startsVisibleCharacter(in: emoji, at: 2))
        XCTAssertTrue(LoomGlyphCaretRules.isPlainEdge(in: emoji, at: 0, start: 0, end: 3))
        XCTAssertTrue(LoomGlyphCaretRules.isCharacter(in: emoji, from: 1, to: 3, startsRun: true))

        let control = "a\nb" as NSString
        XCTAssertFalse(LoomGlyphCaretRules.startsVisibleCharacter(in: control, at: 1))
        XCTAssertFalse(LoomGlyphCaretRules.isPlainEdge(in: control, at: 0, start: 0, end: 3))

        let combining = "e\u{0301}b" as NSString
        XCTAssertFalse(LoomGlyphCaretRules.isPlainEdge(in: combining, at: 0, start: 0, end: 3))
        XCTAssertTrue(LoomGlyphCaretRules.isCharacter(in: combining, from: 0, to: 2, startsRun: true))
        XCTAssertFalse(LoomGlyphCaretRules.isCharacter(in: combining, from: 1, to: 2, startsRun: true))
        XCTAssertTrue(LoomGlyphCaretRules.isCharacter(in: combining, from: 1, to: 2, startsRun: false))

        XCTAssertTrue(LoomGlyphCaretRules.endsWithSpaceAfterWord(in: "hi " as NSString, start: 0, end: 3))
        XCTAssertFalse(LoomGlyphCaretRules.endsWithSpaceAfterWord(in: "hi  " as NSString, start: 0, end: 4))
        XCTAssertFalse(LoomGlyphCaretRules.endsWithSpaceAfterWord(in: " " as NSString, start: 0, end: 1))
        XCTAssertFalse(LoomGlyphCaretRules.endsWithSpaceAfterWord(in: "hi \n" as NSString, start: 0, end: 3))
        XCTAssertTrue(LoomGlyphCaretRules.endsWithSpaceAfterWord(in: "hi 😀" as NSString, start: 0, end: 3))

        XCTAssertEqual(
            LoomGlyphCaretRules.kernedCaretOffset(
                previousPen: 0, previousAdvance: 8, beforeAdvance: 8, beforeKern: 0,
                glyphPen: 8, glyphAdvance: 8, afterAdvance: nil, afterKern: nil, centersInKerning: false
            ),
            8
        )
        XCTAssertNil(
            LoomGlyphCaretRules.kernedCaretOffset(
                previousPen: 0, previousAdvance: 9, beforeAdvance: 8, beforeKern: 0,
                glyphPen: 9, glyphAdvance: 8, afterAdvance: nil, afterKern: nil, centersInKerning: true
            )
        )
        XCTAssertEqual(
            LoomGlyphCaretRules.kernedCaretOffset(
                previousPen: 0, previousAdvance: 12, beforeAdvance: 8, beforeKern: 4,
                glyphPen: 12, glyphAdvance: 8, afterAdvance: 8, afterKern: 0, centersInKerning: true
            ),
            10
        )
        XCTAssertNil(
            LoomGlyphCaretRules.kernedCaretOffset(
                previousPen: 0, previousAdvance: 12, beforeAdvance: 8, beforeKern: 4,
                glyphPen: 12, glyphAdvance: 8, afterAdvance: 8, afterKern: 0, centersInKerning: false
            )
        )
        XCTAssertNil(
            LoomGlyphCaretRules.kernedCaretOffset(
                previousPen: 0, previousAdvance: 12, beforeAdvance: 8, beforeKern: 4,
                glyphPen: 12, glyphAdvance: 0, afterAdvance: 0, afterKern: 0, centersInKerning: true
            )
        )
    }
}
