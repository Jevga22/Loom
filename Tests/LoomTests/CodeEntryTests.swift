import LoomCore
import XCTest

final class CodeEntryTests: XCTestCase {
    private func entry(_ code: String, of count: Int = 5, focused: Int? = nil) -> LoomCodeEntry {
        var entry = LoomCodeEntry()
        entry.resize(to: count)
        for (index, character) in code.enumerated() { _ = entry.set(character.wholeNumberValue, at: index) }
        entry.focused = focused
        return entry
    }

    func testCellsAreCenteredWithTheirGaps() {
        let cells = LoomCodeCells(count: 5, in: CGSize(width: 300, height: 61))
        XCTAssertEqual(cells.frame(0), CGRect(x: 34, y: 11, width: 40, height: 40))
        XCTAssertEqual(cells.frame(4), CGRect(x: 226, y: 11, width: 40, height: 40))
        XCTAssertEqual(LoomCodeCells(count: 1, in: CGSize(width: 60, height: 40)).frame(0), CGRect(x: 10, y: 0, width: 40, height: 40))
        XCTAssertEqual(cells.index(at: CGPoint(x: 34, y: 11)), 0)
        XCTAssertNil(cells.index(at: CGPoint(x: 74, y: 11)))
        XCTAssertEqual(cells.index(at: CGPoint(x: 265, y: 50)), 4)
        XCTAssertNil(cells.index(at: CGPoint(x: 34, y: 51)))
        XCTAssertNil(LoomCodeCells(count: 0, in: CGSize(width: 60, height: 40)).index(at: CGPoint(x: 30, y: 20)))
    }

    func testTheCodeJoinsTheFilledCells() {
        XCTAssertEqual(entry("98").code, "98")
        XCTAssertEqual(entry("9 8").code, "98")
        XCTAssertEqual(entry("9 8").firstEmpty, 1)
        XCTAssertFalse(entry("1234").isComplete)
        XCTAssertTrue(entry("12345").isComplete)
        XCTAssertFalse(LoomCodeEntry().isComplete)
        XCTAssertEqual(LoomCodeEntry.digits(in: "+7 (9٣)-x"), [7, 9, 3])
    }

    func testNumeralsThatAreNotDecimalDigitsDoNotFillCells() {
        XCTAssertEqual(LoomCodeEntry.digits(in: "十1百2万3"), [1, 2, 3])
        XCTAssertEqual(LoomCodeEntry.digits(in: "⑩Ⅻ²①4"), [4])
        XCTAssertEqual(LoomCodeEntry.digits(in: "１٢۳४5"), [1, 2, 3, 4, 5])
    }

    func testResizingKeepsTheDigitsAndTheFocusInRange() {
        var code = entry("12345", focused: 4)
        code.resize(to: 3)
        XCTAssertEqual(code.code, "123")
        XCTAssertEqual(code.focused, 2)
        code.resize(to: 6)
        XCTAssertEqual(code.digits, [1, 2, 3, nil, nil, nil])
        XCTAssertEqual(code.focused, 2)
    }

    func testOnlyARealChangeIsReported() {
        var code = entry("12")
        XCTAssertFalse(code.set(1, at: 0))
        XCTAssertTrue(code.set(4, at: 0))
        XCTAssertTrue(code.set(nil, at: 0))
        XCTAssertFalse(code.set(nil, at: 0))
        XCTAssertFalse(code.set(3, at: 5))
        XCTAssertEqual(code.code, "2")
    }

    func testTheCaretRestsOnTheFirstEmptyCell() {
        XCTAssertEqual(entry("12").restingFocus, 2)
        XCTAssertEqual(entry("12345").restingFocus, 4)
        XCTAssertEqual(LoomCodeEntry().restingFocus, 0)
    }

    func testTypingAdvancesAndTheLastDigitSubmitsACompleteCode() {
        func advance(_ code: String, from index: Int) -> [Int?] {
            let next = entry(code).advance(from: index)
            return [next.focus, next.submits ? 1 : 0]
        }
        XCTAssertEqual(advance("1", from: 0), [1, 0])
        XCTAssertEqual(advance("12345", from: 2), [3, 0])
        XCTAssertEqual(advance("12345", from: 4), [nil, 1])
        XCTAssertEqual(advance("1 345", from: 4), [1, 0])
        XCTAssertEqual(advance("12345", from: 6), [nil, 0])
    }

    func testArrowsWrapAndLeavingACompleteCodeToTheRightSubmits() throws {
        func move(_ code: String, _ focused: Int?, right: Bool) throws -> [Int] {
            let next = try XCTUnwrap(entry(code, focused: focused).move(right: right))
            return [next.focus, next.submits ? 1 : 0]
        }
        XCTAssertEqual(try move("12", 1, right: true), [2, 0])
        XCTAssertEqual(try move("12", 4, right: true), [0, 0])
        XCTAssertEqual(try move("12345", 4, right: true), [0, 1])
        XCTAssertEqual(try move("12345", 3, right: true), [4, 0])
        XCTAssertEqual(try move("12345", 0, right: false), [4, 0])
        XCTAssertEqual(try move("12345", 4, right: false), [3, 0])
        XCTAssertEqual(try move("12", nil, right: true), [1, 0])
        XCTAssertNil(LoomCodeEntry().move(right: true))
    }
}
