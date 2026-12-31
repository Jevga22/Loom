#if canImport(AppKit) && !LOOM_PORTABLE
import AppKit
#endif
import CLoomBridge
import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class TextEditorEventsTests: XCTestCase {
    private struct Step {
        var event: [String]
        var marked = NSRange(location: NSNotFound, length: 0)
        var history: Int
        var scroll: CGFloat
        var changes: [(range: NSRange, text: String)]
        var selection: LoomEditorPose
        var caret: CGRect?
        var line: CGRect
        var used: CGRect
        var hits: [(point: CGPoint, hit: LoomEditorHit)]
    }

    private struct Round {
        var name: String
        var width: CGFloat
        var steps: [Step] = []
    }

    private final class RecordedLines: TextEditorLines {
        var step: Step?
        var wrong: [String] = []
        private let turnsWithLines = ["moveUp", "moveDown", "moveToBeginningOfLine", "moveToEndOfLine", "moveToLeftEnd", "moveToRightEnd", "deleteToEndOfLine"]

        private func isRecorded(_ name: String) -> Bool {
            turnsWithLines.contains(where: name.hasPrefix) || (name.hasPrefix("moveLeft") || name.hasPrefix("moveRight")) && text.string.unicodeScalars.contains(where: LoomTextDirection.belongsToRightToLeftScript)
        }

        override func target(_ name: String, from pose: LoomEditorPose, height: CGFloat?) -> LoomEditorPose? {
            if height == nil, isRecorded(name) {
                let length = step?.changes.reduce(0) { $0 + $1.range.length - $1.text.utf16.count } ?? 0
                guard length > 0 else { return nil }
                return .init(anchor: pose.head, head: pose.head + length, isUpstream: false, hasGoal: false, x: 0, y: 0)
            }
            guard let own = super.target(name, from: pose, height: height) else { return nil }
            return isRecorded(name) ? step?.selection : own
        }

        override func hit(_ point: CGPoint) -> LoomEditorHit {
            if let known = step?.hits.first(where: { abs($0.point.x - point.x) < 0.01 && abs($0.point.y - point.y) < 0.01 }) { return known.hit }
            wrong.append("nothing was asked at \(point)")
            return LoomEditorHit()
        }

        override var used: CGRect { step?.used ?? super.used }

        override func places(_ range: NSRange, upstream: Bool = false) -> TextEditorPlaces {
            var places = super.places(range, upstream: upstream)
            if let step, range == NSRange(location: step.selection.head, length: 0) { places.caret = step.caret ?? CGRect(x: places.caret.minX, y: step.line.minY, width: 1, height: step.line.height) }
            return places
        }
    }

    private final class Editor: LoomTextEditor {
        let size: CGSize

        init(_ lines: TextEditorLines, width: CGFloat, alignment: Bool) {
            size = CGSize(width: width + 8, height: 160)
            super.init(lines, history: TextEditorUndoStack(), attributes: [.font: LoomFont.systemFont(ofSize: 13)])
            caretBlinkInterval = 0
            scrollsWithinBounds = true
            textInset = CGSize(width: 4, height: 3)
            lines.width = width
            layout()
            alignsParagraphsByWritingDirection = alignment
        }

        override var viewport: CGSize? { size }
        override func writeCopy(_ text: NSAttributedString) -> Bool { true }
    }

    private static func plain(_ text: String) -> String {
        var result = "", isEscaped = false
        for letter in text.unicodeScalars {
            if isEscaped {
                result.unicodeScalars.append(["n": "\n", "r": "\r", "t": "\t", "o": "\u{FFFC}", "s": " "][letter] ?? letter)
                isEscaped = false
            } else if letter == "\\" { isEscaped = true } else { result.unicodeScalars.append(letter) }
        }
        return result
    }

    private static let rounds: [Round] = {
        let folder = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("rust/render/tests")
        func lines(_ name: String) -> [[String]] {
            let text = (try? String(contentsOf: folder.appendingPathComponent(name), encoding: .utf8)) ?? ""
            return text.unicodeScalars.split(separator: "\n").map { $0.split(separator: "\t", omittingEmptySubsequences: false).map(String.init) }
        }
        func numbers(_ text: String) -> [CGFloat] { text.split(separator: " ").compactMap { Double($0).map { CGFloat($0) } } }
        func range(_ values: [CGFloat]) -> NSRange { NSRange(location: Int(values[0]), length: Int(values[1])) }
        var places = lines("editor_text_kit.txt").filter { $0[0] == "do" }, rounds: [Round] = [], used = CGRect.zero
        let events = lines("editor_text_kit_events.txt")
        places.removeFirst(max(0, places.count - events.filter { $0[0] != "round" }.count))
        for event in events {
            if event[0] == "round" {
                rounds.append(Round(name: event[1], width: numbers(event[2])[0]))
                continue
            }
            let place = places.removeFirst() + Array(repeating: "", count: 8), to = numbers(place[3]), caret = numbers(place[4])
            if case let box = numbers(place[5]), box.count == 4 { used = CGRect(x: box[0], y: box[1], width: box[2], height: box[3]) }
            let parts = place[2].split(separator: " ").map(String.init)
            var changes: [(range: NSRange, text: String)] = []
            for at in stride(from: 0, to: parts.count, by: 3) {
                let span = NSRange(location: Int(parts[at]) ?? 0, length: Int(parts[at + 1]) ?? 0)
                changes.append((span, parts[at + 2] == "\\e" ? "" : plain(parts[at + 2])))
            }
            let pose = LoomEditorPose(anchor: Int(to[0]), head: Int(to[1]), isUpstream: to[2] != 0, hasGoal: false, x: 0, y: 0)
            let line = CGRect(x: 0, y: caret[caret.count - 2], width: 0, height: caret[caret.count - 1])
            var step = Step(event: [event[0], plain(event[1])], history: Int(event[3]) ?? 0, scroll: numbers(event[4])[0], changes: changes, selection: pose, line: line, used: used, hits: [])
            if caret.count == 3 { step.caret = CGRect(x: caret[0], y: caret[1], width: 1, height: caret[2]) }
            if !event[2].isEmpty { step.marked = range(numbers(event[2])) }
            for press in place.dropFirst(8).map(numbers) where press.count == 5 {
                let index = Int(press[2]), character = Int(press[4])
                step.hits.append((CGPoint(x: press[0], y: press[1]), LoomEditorHit(index: index, character: character, letter: character, nearest: index, isUpstream: press[3] != 0)))
            }
            rounds[rounds.count - 1].steps.append(step)
        }
        return rounds
    }()

    private func send(_ step: Step, to editor: Editor) {
        switch step.event[0] {
        case "type": editor.insert(step.event[1], replacing: NSRange(location: NSNotFound, length: 0))
        case "command": _ = editor.performAction(step.event[1], sender: nil)
        case "mark": editor.mark(step.event[1], selecting: NSRange(location: step.event[1].utf16.count, length: 0), replacing: NSRange(location: NSNotFound, length: 0))
        case "select": editor.select(NSRange(location: step.selection.anchor, length: step.selection.head - step.selection.anchor))
        case "attachment": editor.insertAttachment(LoomTextInlineAttachment(identifier: "a", size: CGSize(width: 18, height: 18), baselineOffset: 4, text: "x"))
        default:
            let numbers = step.event[1].split(separator: " ").compactMap { Double($0) }, down = CGPoint(x: numbers[1], y: numbers[2])
            func press(_ kind: LoomEventKind, _ point: CGPoint) { _ = editor.press(InputEventStub(kind, at: point, clicks: Int(numbers[0])), at: point) }
            press(.primaryDown, down)
            let up = numbers.count == 5 ? CGPoint(x: numbers[3], y: numbers[4]) : down
            if numbers.count == 5 { press(.primaryDragged, up) }
            press(.primaryUp, up)
        }
    }

    private func replay(_ name: String, _ open: (Round) -> (Editor, () -> [String])) {
        let rounds = Self.rounds.filter { $0.name == name }
        XCTAssertEqual(rounds.count, 12)
        XCTAssertGreaterThan(rounds.map(\.steps.count).reduce(0, +), 900)
        for (number, round) in rounds.enumerated() {
            let (editor, wrong) = open(round), text = NSMutableString(string: "")
            for (index, step) in round.steps.enumerated() {
                let note = "\(name) round \(number) step \(index) \(step.event) in \(editor.string.debugDescription) at \(editor.selection)"
                for change in step.changes { text.replaceCharacters(in: change.range, with: change.text) }
                (editor.lines as? RecordedLines)?.step = step
                send(step, to: editor)
                editor.typingAttributes[.font] = LoomFont.systemFont(ofSize: 13)
                XCTAssertEqual(editor.string, text as String, note)
                XCTAssertEqual([editor.anchor, editor.head], [step.selection.anchor, step.selection.head], note)
                XCTAssertEqual(editor.markedRange, step.marked, note)
                XCTAssertEqual([editor.history.canUndo, editor.history.canRedo], [step.history & 1 != 0, step.history & 2 != 0], note)
                XCTAssertEqual(editor.scrollOffset, step.scroll, accuracy: 0.05, note)
                let caret = editor.caretRect(at: editor.head).offsetBy(dx: -4, dy: step.scroll - 3)
                if let place = step.caret { XCTAssertEqual(caret.minX, place.minX, accuracy: 0.05, note) }
                XCTAssertEqual(caret.minY, step.line.minY, accuracy: 0.05, note)
                XCTAssertEqual(caret.maxY, step.line.maxY, accuracy: 0.05, note)
                XCTAssertEqual(wrong(), [], note)
                guard testRun?.failureCount == 0 else { return }
            }
        }
    }

    private func replayRecorded(_ name: String) {
        replay(name) { round in
            let lines = RecordedLines(), editor = Editor(lines, width: round.width, alignment: name != "latin")
            lines.onEdit = { [weak editor] in editor?.processEdit(range: $0, delta: $1, characters: $2, attributes: $3) }
            return (editor, { lines.wrong })
        }
    }

    func testEventsLeaveTheRecordedState() { replayRecorded("latin") }
    func testEventsLeaveTheRecordedStateWithAlignment() { replayRecorded("latin aligned") }
    func testEventsLeaveTheRecordedStateFromRightToLeft() { replayRecorded("bidi") }
    func testEventsLeaveTheRecordedStateInBothDirections() { replayRecorded("both") }

    #if canImport(AppKit) && !LOOM_PORTABLE
    private final class StorageEdits: NSObject, NSTextStorageDelegate {
        weak var editor: LoomTextEditor?

        func textStorage(_ storage: NSTextStorage, didProcessEditing mask: NSTextStorageEditActions, range: NSRange, changeInLength delta: Int) {
            editor?.processEdit(range: range, delta: delta, characters: mask.contains(.editedCharacters), attributes: mask.contains(.editedAttributes))
        }
    }

    private func replayNative(_ name: String) {
        replay(name) { round in
            let lines = TextKitLayout(nil), edits = StorageEdits(), editor = Editor(lines, width: round.width, alignment: name != "latin")
            edits.editor = editor
            lines.attributed.delegate = edits
            return (editor, { _ = edits; return [] })
        }
    }

    func testTextKitLeavesTheRecordedState() { replayNative("latin") }
    func testTextKitLeavesTheRecordedStateWithAlignment() { replayNative("latin aligned") }
    func testTextKitLeavesTheRecordedStateFromRightToLeft() { replayNative("bidi") }
    func testTextKitLeavesTheRecordedStateInBothDirections() { replayNative("both") }
    #endif
}
