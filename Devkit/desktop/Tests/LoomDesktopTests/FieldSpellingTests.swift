@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import LoomSpelling

final class FieldSpellingTests: DesktopTextTestCase {
    private var width: CGFloat = 400
    override var size: CGSize { CGSize(width: width, height: 560) }

    override func tearDown() {
        Screen.speller = nil
        super.tearDown()
    }

    private func checker(work: @escaping LoomSpellingChecker.Work = { find, done in done(find()) }, _ asked: @escaping () -> Void = {}) throws -> LoomSpellingChecker {
        var isReady = false
        return try dictionaryChecker(affixes: "SET UTF-8\nTRY aehlorstw\nSFX S Y 1\nSFX S 0 s .\n", words: "3\nhello\nworld/S\nthe\n") { find, done in
            asked()
            if isReady { return work(find, done) }
            isReady = true
            done(find())
        }
    }

    private func open(_ modifiers: String = ".lineLimit(5)", speller: LoomSpellingChecker? = nil, width: String = "width: 400, ") throws -> (Screen, TypedField) {
        Screen.speller = try speller ?? checker()
        let source = "state text = \"\"\nVStack { TextField(\"Message\", text: $text).id(\"name\")\(modifiers).frame(\(width)height: 90); TextField(\"Other\").id(\"other\") }"
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
        screen.painter.keyWindow = { true }
        draw(screen)
        XCTAssertTrue(screen.focus(on: "name"))
        draw(screen)
        return (screen, try XCTUnwrap(screen.typing))
    }

    private func draw(_ screen: Screen) { screen.frame(size, scale: 1, time: 0) }

    private func type(_ text: String, _ screen: Screen, _ field: TypedField) {
        for letter in text {
            screen.edit(0, session: field.session, range: nil, text: String(letter), selected: nil)
            draw(screen)
        }
    }

    private func menu(_ screen: Screen, _ field: TypedField, at offset: Int) throws -> EditMenu {
        let caret = try XCTUnwrap(screen.caret(field.session, offset..<offset))
        let p = CGPoint(x: caret.minX + 1, y: caret.midY)
        screen.click(p, button: 1)
        draw(screen)
        return try XCTUnwrap(screen.openMenu)
    }

    func testASecretFieldWithSeveralLinesIsNotChecked() throws {
        var asked = 0
        Screen.speller = try checker { asked += 1 }
        let screen: Screen = try open("TextField(\"Message\").id(\"name\").lineLimit(5).secure().frame(width: 400, height: 90)")
        XCTAssertTrue(screen.focus(on: "name"))
        for letter in "wrold " { screen.type(String(letter)) }
        draw(screen)
        XCTAssertEqual(screen.text("name"), "wrold ")
        XCTAssertEqual(asked, 0)
        XCTAssertNil(screen.typing?.spelled)
    }

    func testAQuietFrameDoesNotAskThePageWhatItShows() throws {
        let (screen, field) = try open()
        screen.paste(String(repeating: "hello wrold ", count: 5_000))
        for _ in 0..<12 { draw(screen) }
        let spelled = try XCTUnwrap(field.spelled), asked = spelled.queries
        XCTAssertTrue(spelled.isPending)
        for _ in 0..<12 { draw(screen) }
        XCTAssertEqual(field.spelled?.queries, asked)
    }

    func testAWordIsMarkedWhenTheCaretLeavesIt() throws {
        let (screen, field) = try open()
        type("hello wrold", screen, field)
        XCTAssertEqual(field.marks, [])
        type(",", screen, field)
        XCTAssertEqual(field.marks, [6..<11])
        type(" teh", screen, field)
        XCTAssertEqual(field.marks, [6..<11])
        screen.key("home", modifiers: 0)
        draw(screen)
        XCTAssertEqual(field.marks, [6..<11, 13..<16])
    }

    func testAMarkGoesAwayWhileTheWordIsTypedOnAndMovesWithTheText() throws {
        let (screen, field) = try open()
        type("wrold hello ", screen, field)
        field.select(5..<5)
        type("s", screen, field)
        XCTAssertEqual(field.marks, [])
        type(" ", screen, field)
        XCTAssertEqual(field.marks, [0..<6])
        field.select(0..<0)
        type("the ", screen, field)
        XCTAssertEqual(field.marks, [])
        screen.key("end", modifiers: 0)
        draw(screen)
        XCTAssertEqual(field.marks, [4..<10])
    }

    func testDeletingChecksAtOnceLikeTheMacEditor() throws {
        let (screen, field) = try open()
        type("worlds hello", screen, field)
        field.select(6..<6)
        for _ in 0..<2 { screen.key("backspace", modifiers: 0) }
        draw(screen)
        XCTAssertEqual(field.edit.text, "worl hello")
        XCTAssertEqual(field.marks, [0..<4])
    }

    private func layout(_ screen: Screen, _ field: TypedField) throws -> FieldLayout {
        try FieldLayout(XCTUnwrap(field.element), screen.type, field: nil, texts: screen.painter.texts)
    }

    private func assertVisibleWordsAreChecked(_ screen: Screen, _ field: TypedField, _ step: String, wrong most: Int = 2, line: UInt = #line) throws {
        draw(screen)
        for _ in 0..<8 where field.spelled?.waits == true { draw(screen) }
        let seen = try XCTUnwrap(field.spelled, line: line).seen, all = try XCTUnwrap(Screen.speller).misspellings(in: field.edit.text).filter { $0.overlaps(seen) }
        XCTAssertEqual(field.marks.filter { $0.overlaps(seen) }, all, step, line: line)
        XCTAssertGreaterThan(all.count, most, step, line: line)
        XCTAssertLessThan(seen.count, 2_000, step, line: line)
        XCTAssertGreaterThan(screen.painter.wake ?? .infinity, 0.1, step, line: line)
    }

    func testOnlyTheVisibleLinesOfALongTextAreChecked() throws {
        for part in ["hello wrold ", "hello wrold teh\n", "привет wrold 👍 "] {
            let (screen, field) = try open()
            screen.paste(String(repeating: part, count: 5_000))
            draw(screen)
            try assertVisibleWordsAreChecked(screen, field, "paste")
            for share in [0, 0.5, 0.501, 1, 0.25] {
                let place = Int(Double(field.edit.length) * share)
                field.select(place..<place)
                draw(screen)
                try assertVisibleWordsAreChecked(screen, field, "scroll to \(share)")
            }
            XCTAssertLessThan(field.marks.count, 1_000)
            XCTAssertTrue(try XCTUnwrap(field.spelled).isPending)
        }
    }

    func testVisibleMarksFollowChangesOutsideTheVisibleLines() throws {
        let (screen, field) = try open(".lineLimit(5).fillWidth()", width: "")
        screen.paste(String(repeating: "hello wrold teh the ", count: 2_000))
        draw(screen)
        func look(_ step: String, line: UInt = #line) throws {
            draw(screen)
            field.select(20_000..<20_000)
            draw(screen)
            try assertVisibleWordsAreChecked(screen, field, step, line: line)
            XCTAssertGreaterThan(try XCTUnwrap(field.spelled).seen.lowerBound, 1_000, step, line: line)
        }
        try look("scroll")
        for (text, range) in [("wrold, teh", 0..<0), ("", 30..<4_011), ("\n\nhelo\n", 100..<100), ("the", 7..<9)] {
            screen.edit(0, session: field.session, range: range, text: text, selected: nil)
            try look("replace \(range)")
        }
        for _ in 0..<4 {
            screen.key("z", modifiers: 18)
            try look("undo")
        }
        screen.key("z", modifiers: 19)
        try look("redo")
        for width in [150.0, 220, 400] {
            self.width = width
            try look("width \(width)")
            XCTAssertEqual(try Double(XCTUnwrap(field.element).frame.width), width)
        }
        let speller = try XCTUnwrap(Screen.speller)
        speller.ignore("teh")
        draw(screen)
        let seen = try XCTUnwrap(field.spelled).seen
        XCTAssertEqual(Set(field.marks.filter { $0.overlaps(seen) }.map { field.edit[$0] }), ["wrold"])
        speller.learn("wrold")
        draw(screen)
        XCTAssertFalse(field.marks.contains { $0.overlaps(seen) })
    }

    func testWithoutADictionaryAPastedTextAsksForNoFrames() throws {
        let (screen, field) = try open(speller: dictionaryChecker(affixes: "SET UTF-8\n", words: "1\nпривет\n", language: "ru_RU"))
        screen.paste(String(repeating: "hello wrold ", count: 5_000))
        for _ in 0..<3 { draw(screen) }
        XCTAssertFalse(try XCTUnwrap(field.spelled).waits)
        XCTAssertGreaterThan(screen.painter.wake ?? .infinity, 0.1)
        XCTAssertEqual(field.marks, [])
    }

    func testASecretFieldNeverReachesTheChecker() throws {
        for (arguments, modifier, reached) in [(", text: $text", "", true), (", text: $text", ".secure()", false), ("", ".secretField(\"pin\")", false)] {
            var asked = false
            Screen.speller = try checker({ asked = true })
            let source = "state text = \"\"\nVStack { TextField(\"Message\"\(arguments)).id(\"name\")\(modifier).lineLimit(5).frame(width: 400, height: 90) }"
            let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
            screen.painter.keyWindow = { true }
            draw(screen)
            XCTAssertTrue(screen.focus(on: "name"))
            draw(screen)
            for letter in "wrold teh " {
                screen.type(String(letter))
                draw(screen)
            }
            screen.key("home", modifiers: 0)
            draw(screen)
            XCTAssertEqual(asked, reached, modifier)
            XCTAssertEqual(screen.typing?.marks ?? [], reached ? [0..<5, 6..<9] : [], modifier)
        }
    }

    func testAnEmptyFieldWithALongHintIsDrawn() throws {
        Screen.speller = try checker()
        let hint = String(repeating: "a hint of many lines ", count: 20)
        let source = "state text = \"\"\nVStack { TextField(\"\(hint)\", text: $text).id(\"name\").lineLimit(40).frame(width: 120, height: 40) }"
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
        draw(screen)
        XCTAssertTrue(screen.focus(on: "name"))
        draw(screen)
        let field = try XCTUnwrap(screen.typing)
        XCTAssertGreaterThan(try layout(screen, field).block.lines, 8)
        XCTAssertEqual(try XCTUnwrap(field.spelled).seen, 0..<0)
        var frames = 0
        Screen.speller?.onChange = { frames += 1 }
        type("wrold ", screen, field)
        for _ in 0..<2 {
            XCTAssertEqual(frames, 1)
            draw(screen)
            XCTAssertEqual(field.marks, [0..<5])
            XCTAssertGreaterThan(screen.painter.wake ?? .infinity, 0.1)
        }
        XCTAssertEqual(frames, 1)
    }

    func testAPrefixAndASuffixOfManyLinesDoNotCountAsText() throws {
        let long = String(repeating: "many words ", count: 40)
        for modifiers in [".prefix(\"\(long)\")", ".suffix(\"\(long)\")"] {
            let (screen, field) = try open(".lineLimit(5)\(modifiers)")
            type("hello wrold ", screen, field)
            for place in [0, 12] {
                field.select(place..<place)
                draw(screen)
                let seen = try XCTUnwrap(field.spelled).seen
                XCTAssertTrue((0...12).contains(seen.lowerBound) && (0...12).contains(seen.upperBound), "\(seen)")
            }
            XCTAssertEqual(field.marks, [6..<11])
        }
    }

    func testMarkedTextOfAnInputMethodWaits() throws {
        let (screen, field) = try open()
        type("wrold hello ", screen, field)
        field.select(0..<0)
        screen.edit(1, session: field.session, range: nil, text: "teh", selected: nil)
        draw(screen)
        XCTAssertEqual(field.edit.marked, 0..<3)
        XCTAssertEqual(field.marks, [])
        screen.edit(1, session: field.session, range: nil, text: "teh ", selected: nil)
        draw(screen)
        XCTAssertEqual(field.marks, [])
        screen.edit(0, session: field.session, range: nil, text: "teh", selected: nil)
        draw(screen)
        XCTAssertEqual(field.edit.text, "tehwrold hello ")
        XCTAssertEqual(field.marks, [])
        type(" ", screen, field)
        XCTAssertEqual(field.marks, [0..<3])
        screen.key("end", modifiers: 0)
        draw(screen)
        XCTAssertEqual(field.marks, [0..<3, 4..<9])
    }

    func testComposingAfterAnEmojiKeepsTheCandidateAtTheCaretAndDefersSpelling() throws {
        for (steps, commit) in [(["n", "ni", "nihao"], "你好"), (["に", "にほん", "にほんご", "日本語"], "日本語"), (["ㅎ", "하", "한", "한ㄱ", "한그", "한글"], "한글"), (["´"], "é")] {
            let (screen, field) = try open()
            type("wrold 👍 ", screen, field)
            let start = field.edit.length
            XCTAssertEqual(field.marks, [0..<5])
            for text in steps {
                let length = text.utf16.count, end = start + length
                screen.edit(1, session: field.session, range: nil, text: text, selected: length..<length)
                draw(screen)
                XCTAssertEqual(field.edit.marked, start..<end)
                XCTAssertEqual(field.edit.selection, end..<end)
                let caret = try XCTUnwrap(screen.caret(field.session, end..<end))
                XCTAssertGreaterThan(caret.height, 0)
                XCTAssertEqual(try XCTUnwrap(screen.activeEditor).frame.minX, caret.minX, accuracy: 1)
                XCTAssertEqual(field.marks, [0..<5])
            }
            screen.edit(0, session: field.session, range: nil, text: commit, selected: nil)
            draw(screen)
            XCTAssertNil(field.edit.marked)
            XCTAssertEqual(field.edit.text, "wrold 👍 " + commit)
            type(" teh ", screen, field)
            XCTAssertEqual(field.marks, try XCTUnwrap(Screen.speller).misspellings(in: field.edit.text))
        }
    }

    func testDictionaryChangeWaitsForPreeditToBeCleared() throws {
        let (screen, field) = try open()
        type("teh wrold ", screen, field)
        screen.edit(1, session: field.session, range: nil, text: "ni", selected: 2..<2)
        draw(screen)
        Screen.speller?.ignore("teh")
        draw(screen)
        XCTAssertEqual(field.marks, [0..<3, 4..<9])
        screen.edit(1, session: field.session, range: nil, text: "", selected: 0..<0)
        screen.edit(2, session: field.session, range: nil, text: "", selected: nil)
        draw(screen)
        XCTAssertNil(field.edit.marked)
        XCTAssertEqual(field.edit.text, "teh wrold ")
        XCTAssertEqual(field.marks, [4..<9])
    }

    func testOnlyFieldsWithSeveralLinesAndNoSecretAreChecked() throws {
        for modifiers in ["", ".lineLimit(1)"] {
            var asked = 0
            let (screen, field) = try open(modifiers, speller: checker { asked += 1 })
            type("wrold ", screen, field)
            XCTAssertEqual(field.marks, [], modifiers)
            XCTAssertEqual(asked, 0, modifiers)
            XCTAssertEqual(try menu(screen, field, at: 2).rows.first?.command, .undo, modifiers)
        }
    }

    func testMarksStayWhenTheFieldLosesTheFocusAndComeBack() throws {
        let (screen, field) = try open()
        type("hello wrold", screen, field)
        XCTAssertTrue(screen.focus(on: "other"))
        draw(screen)
        XCTAssertEqual(field.spelled?.isLeft, true)
        XCTAssertEqual(field.marks, [6..<11])
        XCTAssertTrue(screen.focus(on: "name"))
        draw(screen)
        XCTAssertEqual(field.spelled?.isLeft, false)
        XCTAssertEqual(screen.typing?.marks, [6..<11])
    }

    func testMarksStayInEveryFieldThatLostTheFocus() throws {
        let names = ["one", "two", "three"]
        Screen.speller = try checker()
        let source = "state one = \"\"\nstate two = \"\"\nstate three = \"\"\nVStack { " + names.map { "TextField(\"Message\", text: $\($0)).id(\"\($0)\").lineLimit(5).frame(width: 400, height: 60)" }.joined(separator: "; ") + " }"
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
        draw(screen)
        var fields: [TypedField] = []
        for round in 0..<2 {
            for name in names {
                XCTAssertTrue(screen.focus(on: name))
                draw(screen)
                let field = try XCTUnwrap(screen.typing)
                if round == 0 { fields.append(field) }
                type("wrold ", screen, field)
            }
        }
        XCTAssertEqual(fields.map(\.marks), Array(repeating: [0..<5, 6..<11], count: 3))
        XCTAssertEqual(screen.typing?.marks, [0..<5, 6..<11])
    }

    func testTheMenuOpensWholeWhenTheGuessesAreFound() throws {
        var answers: [() -> Void] = []
        let (screen, field) = try open(speller: checker(work: { find, done in answers.append { done(find()) } }))
        type("hello wrold ", screen, field)
        let waiting = try menu(screen, field, at: 8)
        XCTAssertFalse(waiting.isReady)
        XCTAssertEqual(answers.count, 1)
        XCTAssertGreaterThan(screen.accessNodes().filter { $0.role != .menuItem }.count, 0)
        XCTAssertEqual(screen.accessNodes().filter { $0.role == .menuItem }.count, 0)
        type("x", screen, field)
        for key in ["down", "return", "space"] { screen.key(key, modifiers: 0) }
        draw(screen)
        XCTAssertEqual(field.edit.text, "hello wrold ")
        XCTAssertEqual(screen.openMenu?.isReady, false)
        answers.removeFirst()()
        draw(screen)
        let menu = try XCTUnwrap(screen.openMenu)
        XCTAssertTrue(menu.isReady)
        XCTAssertNil(menu.selected)
        XCTAssertEqual(menu.rows.first?.command, .guess("world"))
        XCTAssertGreaterThan(screen.accessNodes().filter { $0.role == .menuItem }.count, 5)
        screen.choose(.guess("world"))
        XCTAssertEqual(field.edit.text, "hello world ")
    }

    func testLateGuessesDoNotOpenAClosedMenu() throws {
        var answers: [() -> Void] = []
        let (screen, field) = try open(speller: checker(work: { find, done in answers.append { done(find()) } }))
        type("hello wrold teh ", screen, field)
        _ = try menu(screen, field, at: 8)
        screen.key("escape", modifiers: 0)
        draw(screen)
        XCTAssertNil(screen.openMenu)
        XCTAssertNil(screen.closingMenu)
        _ = try menu(screen, field, at: 14)
        answers.removeFirst()()
        XCTAssertEqual(screen.openMenu?.isReady, false)
        answers.removeFirst()()
        XCTAssertEqual(screen.openMenu?.misspelling?.word, "teh")
        screen.key("escape", modifiers: 0)
        _ = try menu(screen, field, at: 8)
        XCTAssertTrue(screen.focus(on: "other"))
        answers.removeFirst()()
        XCTAssertNil(screen.openMenu)
    }

    func testAClosedMenuStopsItsSearch() throws {
        var searches: [() -> [UInt32]] = []
        let (screen, field) = try open(speller: checker(work: { find, _ in searches.append(find) }))
        type("hello wrold ", screen, field)
        _ = try menu(screen, field, at: 8)
        let first = try XCTUnwrap(searches.first)
        XCTAssertEqual(String(decoding: first().map(UInt16.init), as: UTF16.self), "world\nworld\nworlds\n")
        screen.key("escape", modifiers: 0)
        draw(screen)
        _ = try menu(screen, field, at: 8)
        XCTAssertEqual(searches.map { String(decoding: $0().map(UInt16.init), as: UTF16.self) }, ["", "world\nworld\nworlds\n"])
    }

    func testAGuessReplacesTheWordInOneStep() throws {
        let (screen, field) = try open()
        type("hello wrold ", screen, field)
        let menu = try menu(screen, field, at: 8)
        XCTAssertEqual(menu.rows.first?.command, .guess("world"))
        XCTAssertEqual(menu.rows.map(\.command).suffix(7), EditMenu.Command.editing[...])
        let row = try XCTUnwrap(menu.rows.first).frame
        XCTAssertEqual(menu.command(at: CGPoint(x: row.midX, y: row.midY)), .guess("world"))
        screen.choose(.guess("world"))
        draw(screen)
        XCTAssertEqual(field.edit.text, "hello world ")
        XCTAssertEqual(field.marks, [])
        screen.key("z", modifiers: 18)
        draw(screen)
        XCTAssertEqual(field.edit.text, "hello wrold ")
        XCTAssertEqual(field.marks, [6..<11])
    }

    func testTheMenuOfAWrongWordIsInTheLanguageOfTheApp() throws {
        let (screen, field) = try open()
        screen.environment.fallback = DefaultEnvironment(strings: ["VoiceOver.Common.Undo": "Отменить", "uRl-iY-unG.title": "Вырезать", "Ruw-6m-B2m.title": "Выделить весь текст этого поля"])
        type("hello wrold ", screen, field)
        let menu = try menu(screen, field, at: 8), words = ["world", "worlds", "Ignore Spelling", "Learn Spelling", "Отменить", "Redo", "Вырезать", "Copy", "Paste", "Delete", "Выделить весь текст этого поля"]
        XCTAssertEqual(screen.accessNodes().map(\.label), words)
        XCTAssertGreaterThan(menu.frame.width, 160)
    }

    func testTheMenuOfASelectedWordOffersCorrections() throws {
        let (screen, field) = try open()
        type("hello wrold ", screen, field)
        field.select(6..<11)
        XCTAssertEqual(try menu(screen, field, at: 8).rows.first?.command, .guess("world"))
    }

    func testIgnoreAndLearnTakeTheMarkAway() throws {
        for command in [EditMenu.Command.ignoreSpelling, .learnSpelling] {
            let (screen, field) = try open()
            type("wrold hello ", screen, field)
            XCTAssertTrue(try menu(screen, field, at: 2).rows.contains { $0.command == command })
            screen.choose(command)
            draw(screen)
            XCTAssertEqual(field.edit.text, "wrold hello ")
            XCTAssertEqual(field.marks, [])
        }
    }

    func testARightWordHasThePlainMenu() throws {
        let (screen, field) = try open()
        type("hello wrold ", screen, field)
        let menu = try menu(screen, field, at: 2)
        XCTAssertEqual(menu.rows.map(\.command), EditMenu.Command.editing)
        XCTAssertEqual(menu.frame.width, EditMenu.width)
    }

    func testNoGuessesCannotBeChosen() throws {
        let (screen, field) = try open()
        type("qqqqqqqq hello ", screen, field)
        let menu = try menu(screen, field, at: 3), row = try XCTUnwrap(menu.rows.first)
        XCTAssertEqual(row.command, .noGuesses)
        XCTAssertNil(menu.command(at: CGPoint(x: row.frame.midX, y: row.frame.midY)))
        screen.choose(.noGuesses)
        XCTAssertEqual(field.edit.text, "qqqqqqqq hello ")
    }

    func testTheMenuKeepsItsLastRowInsideASmallWindow() throws {
        let words = (0..<20).map { "wa\(String(UnicodeScalar(UInt8(97 + $0))))d" }.joined(separator: "\n")
        Screen.speller = try dictionaryChecker(affixes: "SET UTF-8\nTRY abcdefghijklmnopqrst\n", words: "20\n\(words)\n")
        let small = CGSize(width: 300, height: 360)
        let screen = try Screen(document: LoomCompiler.compile("TextField(\"Message\").id(\"name\").lineLimit(5).frame(width: 300, height: 90)"), title: "", size: small, state: [:])
        screen.frame(small, scale: 1, time: 0)
        XCTAssertTrue(screen.focus(on: "name"))
        let field = try XCTUnwrap(screen.typing)
        for letter in "wazd " { screen.edit(0, session: field.session, range: nil, text: String(letter), selected: nil) }
        screen.frame(small, scale: 1, time: 0)
        screen.down(CGPoint(x: 20, y: 14), button: 1, clicks: 1, modifiers: 0)
        let menu = try XCTUnwrap(screen.openMenu), last = try XCTUnwrap(menu.rows.last)
        XCTAssertEqual(last.command, .selectAll)
        XCTAssertLessThanOrEqual(last.frame.maxY, small.height)
        XCTAssertGreaterThan(menu.rows.count, EditMenu.Command.editing.count + 2)
    }
}
