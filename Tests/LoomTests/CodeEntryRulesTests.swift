@testable import LoomCore
import XCTest

final class CodeEntryRulesTests: XCTestCase {
    func testResizeToZeroOrNegativeClearsFocusWithoutUnderflow() {
        var entry = LoomCodeEntry()
        entry.resize(to: 4)
        entry.focused = 2
        _ = entry.set(7, at: 0)

        entry.resize(to: 0)
        XCTAssertTrue(entry.digits.isEmpty)
        XCTAssertNil(entry.focused)

        entry.resize(to: 3)
        entry.focused = 2
        entry.resize(to: -5)
        XCTAssertTrue(entry.digits.isEmpty)
        XCTAssertNil(entry.focused)
    }

    func testShowReturnsChangedIndicesAndKeepsFocusOnUnchangedCode() {
        var entry = LoomCodeEntry()
        entry.resize(to: 4)
        entry.focused = 3

        XCTAssertEqual(entry.show("12"), [0, 1])
        XCTAssertEqual(entry.code, "12")
        XCTAssertEqual(entry.focused, 2)

        entry.focused = 3
        XCTAssertEqual(entry.show("1-2"), [])
        XCTAssertEqual(entry.focused, 3)

        XCTAssertEqual(entry.caret, 2)
        XCTAssertEqual(entry.cell(at: 2), 3)
        XCTAssertEqual(entry.cell(at: 0), 0)
        XCTAssertEqual(entry.cell(at: 1), 1)
        XCTAssertEqual(LoomCodeEntry.sanitized("a1b2c3d4e5", limit: 4), "1234")
    }

    func testDigitCellsTrackEnteringAndLeavingPoses() {
        var entry = LoomCodeEntry()
        entry.resize(to: 2)
        _ = entry.show("5")

        var cells = LoomCodeDigitCells()
        cells.show(entry, at: 1.0)
        XCTAssertFalse(cells.isMoving(at: 1.0))
        XCTAssertEqual(cells.digits(in: 0, at: 1.0), [.init(text: "5", pose: .init(rise: 0, scale: 1, opacity: 1))])

        _ = entry.show("9")
        cells.show(entry, at: 2.0)
        XCTAssertTrue(cells.isMoving(at: 2.05))
        let mid = cells.digits(in: 0, at: 2.05)
        XCTAssertEqual(mid.map(\.text), ["5", "9"])
        cells.show(entry, at: 2.5)
        XCTAssertFalse(cells.isMoving(at: 2.5))
        XCTAssertEqual(cells.digits(in: 0, at: 2.5).map(\.text), ["9"])
    }
}
