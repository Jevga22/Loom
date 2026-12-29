import XCTest
import LoomCore

final class FieldEditModelTests: XCTestCase {
    func testReplacingTheContentsKeepsTheSessionAndACopyKeepsItsOwnUndo() {
        var field = LoomFieldEditor(text: "A", sessionID: 41)
        XCTAssertTrue(field.commitText("B", newCursorPosition: 1, session: 41).committed)
        var copy = field
        field.edit = LoomTextEdit("C")
        XCTAssertTrue(copy.revert().committed)
        XCTAssertEqual(copy.text, "A")
        XCTAssertTrue(field.commitText("D", newCursorPosition: 1, session: 99).rejected)
        XCTAssertTrue(field.commitText("D", newCursorPosition: 1, session: 41).committed)
        XCTAssertEqual(field.text, "CD")
        XCTAssertEqual(field.commitCount, 2)
    }

    func testUTF16RoundTripAndBoundaries() {
        let editor = LoomFieldEditor(text: "a😀b👨‍👩‍👧‍👦e\u{0301}你")
        XCTAssertEqual(editor.text.count, 6)
        XCTAssertEqual(editor.utf16Count, 1 + 2 + 1 + 11 + 2 + 1)

        let expectedUTF16 = [0, 1, 3, 4, 15, 17, 18]
        for (charIndex, utf16) in expectedUTF16.enumerated() {
            XCTAssertEqual(editor.utf16Offset(forCharacter: charIndex), utf16)
            XCTAssertEqual(editor.characterIndex(forUTF16: utf16, rounding: .down), charIndex)
            XCTAssertEqual(editor.characterIndex(forUTF16: utf16, rounding: .up), charIndex)
        }

        XCTAssertEqual(editor.characterIndex(forUTF16: 2, rounding: .down), 1)
        XCTAssertEqual(editor.characterIndex(forUTF16: 2, rounding: .up), 2)

        XCTAssertEqual(editor.characterIndex(forUTF16: 7, rounding: .down), 3)
        XCTAssertEqual(editor.characterIndex(forUTF16: 7, rounding: .up), 4)

        XCTAssertEqual(editor.characterIndex(forUTF16: 16, rounding: .down), 4)
        XCTAssertEqual(editor.characterIndex(forUTF16: 16, rounding: .up), 5)

        XCTAssertEqual(editor.characterIndex(forUTF16: -100, rounding: .down), 0)
        XCTAssertEqual(editor.characterIndex(forUTF16: 999, rounding: .up), 6)
    }

    func testBoundsClampingOnRangesAndQueries() {
        var editor = LoomFieldEditor(text: "hi😀", sessionID: 1)
        _ = editor.setSelection(utf16Start: -50, utf16End: 500, session: 1)
        XCTAssertEqual(editor.selection, 0..<3)
        XCTAssertEqual(editor.utf16Selection, LoomUTF16Range(start: 0, end: 4))

        _ = editor.setSelection(utf16Start: 3, utf16End: 3, session: 1)
        XCTAssertEqual(editor.selection, 2..<2)
        XCTAssertEqual(editor.utf16Selection, LoomUTF16Range(start: 2, end: 2))

        _ = editor.setSelection(utf16Start: 4, utf16End: 1, session: 1)
        XCTAssertEqual(editor.selection, 1..<3)
        XCTAssertEqual(editor.selectedText, "i😀")

        _ = editor.setComposingRegion(utf16Start: 3, utf16End: -4, session: 1)
        XCTAssertEqual(editor.marked, 0..<3)

        let negativeDelete = editor.deleteSurroundingText(beforeUTF16: -1, afterUTF16: 0, session: 1)
        XCTAssertTrue(negativeDelete.rejected)
        XCTAssertEqual(editor.text, "hi😀")

        let negativeCodePointDelete = editor.deleteSurroundingTextInCodePoints(beforeCodePoints: 0, afterCodePoints: -2, session: 1)
        XCTAssertTrue(negativeCodePointDelete.rejected)
        XCTAssertEqual(editor.text, "hi😀")

        XCTAssertEqual(editor.textBeforeCursor(maxUTF16: -5), "")
        XCTAssertEqual(editor.textAfterCursor(maxUTF16: -5), "")
    }
}
