import LoomCore
import XCTest

final class LoomTextEditTests: XCTestCase {
    private let family = "👨‍👩‍👧"

    func testEveryRandomEditKeepsRangesValid() {
        var random = SystemRandomNumberGenerator()
        let pieces = ["", "a", "é", "e\u{301}", "\u{301}", "に", "日本語", "😀", family, "🇯🇵", "\n", "\u{200d}"]
        var edit = LoomTextEdit(limit: 40, multiline: true)
        for _ in 0..<4_000 {
            let a = Int.random(in: -2...edit.length + 2, using: &random), b = Int.random(in: -2...edit.length + 2, using: &random)
            let range = Bool.random(using: &random) ? min(a, b)..<max(a, b) : nil
            let piece = pieces.randomElement(using: &random) ?? ""
            switch Int.random(in: 0..<8, using: &random) {
            case 0, 1: edit.replace(range, with: piece)
            case 2, 3: edit.mark(range, with: piece, selected: Bool.random(using: &random) ? 0..<1 : nil)
            case 4: edit.place(a, extending: Bool.random(using: &random))
            case 5: edit.unmark()
            case 6: edit.cancel()
            default: edit.revert()
            }
            for offset in [edit.anchor, edit.caret, edit.marked?.lowerBound ?? 0, edit.marked?.upperBound ?? 0] {
                XCTAssertEqual(edit.snapped(offset), offset)
            }
        }
    }
}
