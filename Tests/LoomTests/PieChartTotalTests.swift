import Foundation
import LoomCore
import XCTest

final class PieChartTotalTests: XCTestCase {
    private func total(_ text: String, width: CGFloat = 1000, digitWidth: CGFloat = 9, widths: [String: CGFloat] = [:]) -> PieChartTotal<CGFloat> {
        PieChartTotal(text, fontSize: 15, width: width, digitWidth: digitWidth, height: 20) { character, remaining in
            (remaining, widths[character] ?? 8)
        }
    }

    func testCharactersFollowEachOtherAndNarrowDigitsWidenTheLine() {
        let line = total("1.7 GB", widths: ["1": 5, ".": 3, " ": 7, "G": 10])
        XCTAssertEqual(line.cells.map(\.text), ["1", ".", "7", " ", "G", "B"])
        XCTAssertEqual(line.cells.map(\.x), [0, 5, 8, 16, 20, 30])
        XCTAssertEqual(line.cells.map(\.advance), [5, 3, 8, 4, 10, 8])
        XCTAssertEqual(line.size, CGSize(width: 43, height: 20))
        XCTAssertEqual(line.fontSize, 15)
    }

    func testEachCharacterGetsTheWidthThatIsLeft() {
        let line = total("1a. b", width: 50, digitWidth: 9, widths: ["1": 5, ".": 3, " ": 12])
        XCTAssertEqual(line.cells.map(\.glyph), [50, 43, 37, 35, 25])
    }

    func testOnlyDigitsCountAsNumbers() {
        let segments = total("7 %-").segments
        XCTAssertEqual(segments.map(\.text), ["7", " ", "%", "-"])
        XCTAssertEqual(segments.map(\.numeric), [true, false, false, false])
    }

    func testEmptyTextTakesNoSpace() {
        let line = total("")
        XCTAssertEqual(line.size, .zero)
        XCTAssertTrue(line.cells.isEmpty)
        XCTAssertTrue(line.segments.isEmpty)
    }

    private func fit(_ limit: CGFloat, perPoint: CGFloat) -> (total: PieChartTotal<CGFloat>, tries: [CGFloat], widths: [CGFloat]) {
        var tries: [CGFloat] = [], widths: [CGFloat] = []
        let total = PieChartTotal<CGFloat>.fitting(limit) { fontSize, width in
            tries.append(fontSize)
            widths.append(width)
            return PieChartTotal(String(repeating: "a", count: 10), fontSize: fontSize, width: width, digitWidth: 0, height: fontSize) { _, remaining in
                (remaining, fontSize * perPoint)
            }
        }
        return (total, tries, widths)
    }

    func testTheFontShrinksUntilTheTextFits() {
        let large = fit(150, perPoint: 1)
        XCTAssertEqual(large.tries, [15])
        XCTAssertEqual(large.total.size.width, 150)

        let smaller = fit(125, perPoint: 1)
        XCTAssertEqual(smaller.tries, [15, 14, 13, 12])
        XCTAssertEqual(smaller.total.fontSize, 12)
        XCTAssertEqual(smaller.total.size, CGSize(width: 120, height: 12))
        XCTAssertTrue(smaller.widths.allSatisfy { $0 == .greatestFiniteMagnitude })
    }
}
