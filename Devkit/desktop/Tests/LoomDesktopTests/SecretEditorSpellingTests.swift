import LoomCompiler
import LoomCore
import LoomNavigation
@testable import LoomSpelling
@testable import LoomUI
import XCTest

final class Heard: @unchecked Sendable {
    private let lock = NSLock()
    private var all: [String] = []

    func add(_ letters: [UInt16]) {
        lock.lock()
        defer { lock.unlock() }
        all.append(String(decoding: letters, as: UTF16.self))
    }

    var texts: [String] {
        lock.lock()
        defer { lock.unlock() }
        return all
    }
}

final class SecretEditorSpellingTests: XCTestCase {
    private enum Mark: CaseIterable { case view, around, reader }

    private let window = LoomViewWindow(size: CGSize(width: 300, height: 200))
    private let around = LoomHostView(frame: CGRect(x: 0, y: 0, width: 300, height: 200))
    private let heard = Heard()
    private var editors: [LoomTypesetEditor] = []
    private let none = NSRange(location: NSNotFound, length: 0)

    override func tearDown() {
        editors.forEach { $0.detach() }
        (LoomTypesetEditor.speller, editors) = (nil, [])
        super.tearDown()
    }

    private func useSpeller(waits: Bool = false) throws {
        let speller = try dictionaryChecker(affixes: "SET UTF-8\nTRY aehlorstw\n", words: "3\nhello\nworld\nthe\n", inBackground: waits)
        speller.heard = { [heard] in heard.add($0) }
        speller.onChange = LoomTypesetEditor.checkSpellingAgain
        LoomTypesetEditor.speller = speller
    }

    private func open(_ prepare: (LoomView) -> Void = { _ in }) throws -> (editor: LoomTypesetEditor, view: LoomView) {
        let view = LoomView(document: try LoomCompiler.compile("Rect().fillWidth().fillHeight()"), frame: CGRect(x: 20, y: 10, width: 200, height: 100), trust: .app)
        window.root.addSubview(around)
        around.addSubview(view)
        prepare(view)
        let editor = LoomTypesetEditor()
        editor.caretBlinkInterval = 0
        editor.isContinuousSpellCheckingEnabled = true
        editor.attach(to: view)
        window.makeFirstResponder(view)
        editors.append(editor)
        return (editor, view)
    }

    private func set(_ mark: Mark, _ secret: Bool, on view: LoomView) {
        switch mark {
        case .view: view.setAccessibilitySubrole(secret ? .secureTextField : nil)
        case .around: around.setAccessibilitySubrole(secret ? .secureTextField : nil)
        case .reader: view.accessibility.isSecure = secret
        }
    }

    private func type(_ text: String, into editor: LoomTypesetEditor) { text.forEach { editor.insert(String($0), replacing: none) } }

    private func marked(_ editor: LoomTypesetEditor) -> [String] {
        let marks = (0..<editor.length).map { editor.spellingMark(at: $0) == .spelling }, letters = Array(editor.string.utf16)
        return marks.indices.split { !marks[$0] }.map { String(decoding: letters[$0], as: UTF16.self) }
    }

    private func misspelling(at index: Int, of editor: LoomTypesetEditor, done: @escaping (LoomMisspelling?) -> Void) {
        let caret = editor.caretRect(at: index)
        editor.misspelling(at: CGPoint(x: caret.midX, y: caret.midY), done: done)
    }

    private func askEveryWay(_ editor: LoomTypesetEditor) {
        editor.checkTextNow()
        editor.isContinuousSpellCheckingEnabled = false
        editor.isContinuousSpellCheckingEnabled = true
        editor.isGrammarCheckingEnabled = true
        _ = editor.performCommand("checkSpelling:")
        _ = editor.performCommand("replaceTextInSelection:")
        editor.select(NSRange(location: 0, length: 0))
        LoomTypesetEditor.checkSpellingAgain()
        var found: [LoomMisspelling?] = []
        misspelling(at: 2, of: editor) { found.append($0) }
        XCTAssertEqual(found.map { $0?.word }, [nil])
        editor.select(NSRange(location: editor.length, length: 0))
    }

    func testASecretEditorGivesNothingToTheSpeller() throws {
        try useSpeller()
        for mark in Mark.allCases {
            let (editor, view) = try open { set(mark, true, on: $0) }
            editor.isAutomaticSpellingCorrectionEnabled = true
            type("wrold teh ", into: editor)
            XCTAssertEqual(editor.string, "wrold teh ", "\(mark)")
            editor.setAttributedText(NSAttributedString(string: "wrold hello", attributes: editor.typingAttributes))
            askEveryWay(editor)
            XCTAssertEqual(marked(editor), [], "\(mark)")
            XCTAssertEqual(heard.texts, [], "\(mark)")
            editor.detach()
            set(mark, false, on: view)
            view.removeFromSuperview()
            editors = []
        }
    }

    func testAMarkSetAfterTypingDropsTheMarksAndTakenAwayChecksAgain() throws {
        try useSpeller()
        for mark in Mark.allCases {
            let (editor, view) = try open()
            type("wrold hello ", into: editor)
            XCTAssertEqual(marked(editor), ["wrold"], "\(mark)")
            set(mark, true, on: view)
            XCTAssertEqual(marked(editor), [], "\(mark)")
            let asked = heard.texts
            editor.isAutomaticSpellingCorrectionEnabled = true
            type("teh ", into: editor)
            XCTAssertEqual(editor.string, "wrold hello teh ", "\(mark)")
            askEveryWay(editor)
            XCTAssertEqual(marked(editor), [], "\(mark)")
            XCTAssertEqual(heard.texts, asked, "\(mark)")
            editor.isAutomaticSpellingCorrectionEnabled = false
            set(mark, false, on: view)
            XCTAssertEqual(marked(editor), ["wrold", "teh"], "\(mark)")
            editor.detach()
            view.removeFromSuperview()
            editors = []
        }
    }

    func testAViewMovedIntoASecretFieldStaysUncheckedOnceTakenOut() throws {
        try useSpeller()
        let box = LoomHostView(frame: around.frame)
        box.setAccessibilitySubrole(.secureTextField)
        window.root.addSubview(box)
        let (editor, view) = try open()
        type("wrold ", into: editor)
        box.addSubview(view)
        XCTAssertEqual(marked(editor), [])
        let asked = heard.texts
        view.removeFromSuperview()
        askEveryWay(editor)
        XCTAssertEqual(heard.texts, asked)
        window.root.addSubview(view)
        XCTAssertEqual(marked(editor), ["wrold"])
    }

    func testAWaitingCheckIsNotRunOnTextThatBecameSecret() throws {
        try useSpeller(waits: true)
        let (editor, view) = try open()
        type("wrold ", into: editor)
        XCTAssertTrue(editor.stopAsking != nil)
        set(.view, true, on: view)
        let asked = heard.texts.count
        settle(editor)
        XCTAssertEqual(Array(heard.texts.dropFirst(asked)), [])
        XCTAssertEqual(marked(editor), [])
        let (other, _) = try open()
        type("teh ", into: other)
        settle(other)
        XCTAssertEqual(marked(other), ["teh"])
    }

    func testWaitingGuessesAndCorrectionsAreDroppedWhenTheFieldBecomesSecret() throws {
        try useSpeller(waits: true)
        for secret in [false, true] {
            let (editor, view) = try open()
            type("wrold ", into: editor)
            settle(editor)
            var found: [String?] = []
            misspelling(at: 2, of: editor) { found.append($0?.word) }
            editor.isAutomaticSpellingCorrectionEnabled = true
            type("teh ", into: editor)
            XCTAssertEqual(editor.string, "wrold teh ")
            XCTAssertEqual([found.count, editor.waiting.count], [0, 2])
            if secret { set(.view, true, on: view) }
            let asked = heard.texts.count
            settle(editor)
            XCTAssertEqual(found, [secret ? nil : "wrold"])
            XCTAssertEqual(editor.string, secret ? "wrold teh " : "wrold the ")
            if secret { XCTAssertEqual(Array(heard.texts.dropFirst(asked)), []) }
            set(.view, false, on: view)
            editor.detach()
            view.removeFromSuperview()
            editors = []
        }
    }
}
