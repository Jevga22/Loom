import CLoomHost
@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore

final class TextDragTests: DesktopTextTestCase {
    override var size: CGSize { CGSize(width: 300, height: 400) }
    override var holdsClock: Bool { true }
    private let control: UInt32 = 18

    private func open(_ body: String, note: String = "one two three") throws -> Screen {
        try super.open("""
        state note = "\(note)"
        state other = "abc def"
        VStack { \(body) }
        """, held: true)
    }

    private func note(_ options: String = "", text: String = "one two three", selecting range: Range<Int> = 0..<4) throws -> (Screen, TypedField) {
        let screen = try open("TextField(\"Note\", text: $note)\(options).id(\"note\").fillWidth()", note: text)
        XCTAssertTrue(screen.focus(on: "note"))
        let field = try XCTUnwrap(screen.typing)
        field.select(range)
        screen.frame(size, scale: 1, time: 0)
        return (screen, field)
    }

    private func secret() throws -> (Screen, TypedField) { try note(".secure()") }

    private func text(_ screen: Screen, _ id: String) throws -> String {
        screen.frame(size, scale: 1, time: 0)
        return screen.painter.texts.text(try element(screen, id))
    }

    private func place(_ screen: Screen, _ id: String, _ offset: Int, by shift: CGFloat = 0) throws -> CGPoint {
        let place = try searchPlace(screen, id, offset)
        return CGPoint(x: place.x + shift, y: place.y)
    }

    private func row(_ screen: Screen, _ id: String) throws -> CGFloat {
        let e = try element(screen, id)
        return screen.window(e).apply(CGPoint(x: 0, y: e.frame.height / 2)).y
    }

    private func lift(_ screen: Screen, _ start: CGPoint, to end: CGPoint, modifiers: UInt32 = 0) {
        screen.down(start, button: 0, clicks: 1, modifiers: 0)
        screen.move(end, held: true, modifiers: modifiers)
    }

    private func drag(_ screen: Screen, _ start: CGPoint, to end: CGPoint, modifiers: UInt32 = 0) {
        lift(screen, start, to: end, modifiers: modifiers)
        screen.frame(size, scale: 1, time: 0)
        screen.up(end, button: 0, clicks: 1, modifiers: modifiers)
        screen.frame(size, scale: 1, time: 0)
    }

    func testTheAppsOwnDragDropsOnItsViewAndScrollsAListWhileItRests() throws {
        let screen = try open("""
        ScrollView { VStack(spacing: 0) { for i in range(20) key i { Rect().frame(height: 40).dropKinds("app").onDrop { note = text } } } }
            .frame(height: 100).id("list")
        """)
        screen.frame(size, scale: 1, time: 0)
        let list = try element(screen, "list"), edge = screen.window(list).apply(CGPoint(x: 20, y: 95))
        screen.dragApp("token", to: edge, lands: false)
        for time in [0.4, 0.5, 0.6] { screen.frame(size, scale: 1, time: time) }
        XCTAssertGreaterThan(try element(screen, "list").scrollOffset.y, 0)
        XCTAssertTrue(screen.dragApp("token", to: edge, lands: true))
        XCTAssertEqual(screen.runtime.value(of: "note"), .string("token"))
    }

    func testSelectedTextMovesWithinItsFieldAsOneUndoStep() throws {
        for options in ["", ".lineLimit(4)"] {
            let (screen, field) = try note(options)
            let start = try place(screen, "note", 1), end = try place(screen, "note", 8)
            lift(screen, start, to: end)
            screen.frame(size, scale: 1, time: 0)
            XCTAssertEqual(field.edit.selection, 0..<4, options)
            XCTAssertEqual(field.edit.text, "one two three", options)
            screen.up(end, button: 0, clicks: 1, modifiers: 0)
            screen.frame(size, scale: 1, time: 0)
            XCTAssertNil(screen.tooltip, options)
            XCTAssertEqual(try text(screen, "note"), "two one three", options)
            XCTAssertEqual(field.edit.selected, "one ", options)
            XCTAssertEqual(field.edit.undoDepth, 1, options)
            screen.key("z", modifiers: control)
            XCTAssertEqual(try text(screen, "note"), "one two three", options)
            XCTAssertEqual(field.edit.selection, 0..<4, options)
        }
    }

    func testHeldTextLightsUpNoButtonThatMovesUnderIt() throws {
        let screen = try open("TextField(\"Note\", text: $note).id(\"note\"); if other != \"\" { Rect().frame(width: 300, height: 90) }; Rect().frame(width: 300, height: 250).hoverColor(.red).onTap {}")
        XCTAssertTrue(screen.focus(on: "note"))
        try XCTUnwrap(screen.typing).select(0..<4)
        screen.frame(size, scale: 1, time: 0)
        let end = CGPoint(x: 150, y: 110)
        lift(screen, try place(screen, "note", 1), to: end)
        screen.runtime.set("other", .string(""))
        for step in 1...3 { screen.frame(size, scale: 1, time: Double(step)) }
        XCTAssertNil(screen.highlighted)
        screen.up(end, button: 0, clicks: 1, modifiers: 0)
        XCTAssertNotNil(screen.highlighted)
    }

    func testControlCopiesTheText() throws {
        let (screen, field) = try note()
        let end = try place(screen, "note", 8)
        lift(screen, try place(screen, "note", 1), to: end, modifiers: control)
        screen.move(end, held: true)
        screen.up(end, button: 0, clicks: 1, modifiers: control)
        XCTAssertEqual(try text(screen, "note"), "one two one three")
        XCTAssertEqual(field.edit.selection, 8..<12)
    }

    func testAClickInsideTheSelectionStillSetsTheCaret() throws {
        let (screen, field) = try note(selecting: 0..<7)
        let start = try place(screen, "note", 5)
        lift(screen, start, to: CGPoint(x: start.x + 2, y: start.y))
        XCTAssertEqual(field.edit.selection, 0..<7)
        screen.up(CGPoint(x: start.x + 2, y: start.y), button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(field.edit.selection, 5..<5)
        XCTAssertEqual(field.edit.text, "one two three")
        field.select(0..<7)
        screen.down(start, button: 0, clicks: 2, modifiers: 0)
        XCTAssertEqual(field.edit.selected, "two")
        screen.up(start, button: 0, clicks: 2, modifiers: 0)
        field.select(0..<3)
        screen.down(start, button: 0, clicks: 1, modifiers: 1)
        XCTAssertEqual(field.edit.selection, 0..<5)
    }

    func testADragOutsideTheSelectionStillSelects() throws {
        let (screen, field) = try note()
        drag(screen, try place(screen, "note", 5), to: try place(screen, "note", 9))
        XCTAssertEqual(field.edit.selection, 5..<9)
        XCTAssertEqual(field.edit.text, "one two three")
    }

    func testADropOnTheTextItselfOrOutsideOfAFieldChangesNothing() throws {
        let (screen, field) = try note(selecting: 0..<7)
        let start = try place(screen, "note", 1)
        for (end, cursor) in [(try place(screen, "note", 5), LOOM_CURSOR_ARROW), (CGPoint(x: 150, y: 390), LOOM_CURSOR_NOT_ALLOWED)] {
            lift(screen, start, to: end)
            screen.up(end, button: 0, clicks: 1, modifiers: 0)
            XCTAssertEqual(field.edit.text, "one two three")
            XCTAssertEqual(field.edit.selection, 0..<7)
            XCTAssertEqual(field.edit.undoDepth, 0)
        }
    }

    func testADropAtTheEdgeOfTheTextItselfLeavesNoUndoStep() throws {
        for (edge, shift) in [(4, CGFloat(-1)), (8, CGFloat(1))] {
            let (screen, field) = try note(selecting: 4..<8)
            screen.type("x")
            screen.key("z", modifiers: control)
            XCTAssertEqual(try text(screen, "note"), "one two three")
            XCTAssertEqual(field.edit.selection, 4..<8)
            let start = try place(screen, "note", 6), end = try place(screen, "note", edge, by: shift)
            lift(screen, start, to: end)
            screen.up(end, button: 0, clicks: 1, modifiers: 0)
            XCTAssertEqual(try text(screen, "note"), "one two three")
            XCTAssertEqual(field.edit.selection, 4..<8)
            XCTAssertEqual(field.edit.undoDepth, 0)
            screen.key("z", modifiers: control | 1)
            XCTAssertEqual(try text(screen, "note"), "one xthree")
        }
    }

    func testEscapeAndAChangeByTheProgramCancelTheDrag() throws {
        let (screen, field) = try note()
        let start = try place(screen, "note", 1), end = try place(screen, "note", 8)
        lift(screen, start, to: end)
        XCTAssertTrue(screen.takes("escape", modifiers: 0))
        screen.move(start, held: true)
        screen.up(end, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(field.edit.text, "one two three")
        XCTAssertEqual(field.edit.selection, 0..<4)
        XCTAssertTrue(screen.typing?.element === field.element)
        lift(screen, start, to: end)
        screen.change(0) { $0.set("note", .string("four five six")) }
        screen.frame(size, scale: 1, time: 0)
        screen.up(end, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(try text(screen, "note"), "four five six")
    }

    func testTheHostGetsTheTextOfADragUntilItEnds() throws {
        let kept = RenderWindows.current, window = TestRenderWindow()
        defer { RenderWindows.current = kept }
        RenderWindows.current = window
        let (screen, field) = try note()
        let start = try place(screen, "note", 1), end = try place(screen, "note", 8)
        lift(screen, start, to: CGPoint(x: start.x + 1, y: start.y))
        XCTAssertEqual(window.offers, [])
        screen.move(end, held: true)
        screen.move(CGPoint(x: -1, y: -1), held: true)
        XCTAssertEqual(window.offers, ["one "])
        screen.settlePress()
        XCTAssertEqual(window.offers, ["one ", ""])
        XCTAssertEqual(field.edit.text, "one two three")
        XCTAssertEqual(field.edit.selection, 0..<4)
        drag(screen, start, to: end)
        XCTAssertEqual(window.offers, ["one ", "", "one ", ""])
        let (hidden, _) = try secret()
        drag(hidden, try place(hidden, "note", 1), to: try place(hidden, "note", 8))
        XCTAssertEqual(window.offers.count, 4)
    }

    func testAnotherFieldGetsACopyAndTheFocus() throws {
        let screen = try open("""
        TextField("Note", text: $note).id("note").fillWidth()
        TextField("Other", text: $other).lineLimit(3).id("other").fillWidth()
        """)
        let end = try place(screen, "other", 4)
        XCTAssertTrue(screen.focus(on: "note"))
        try XCTUnwrap(screen.typing).select(4..<8)
        screen.frame(size, scale: 1, time: 0)
        drag(screen, try place(screen, "note", 5), to: end)
        XCTAssertEqual(try text(screen, "note"), "one two three")
        XCTAssertEqual(try text(screen, "other"), "abc two def")
        let field = try XCTUnwrap(screen.typing)
        XCTAssertTrue(try field.element === element(screen, "other"))
        XCTAssertEqual(field.edit.selected, "two ")
        screen.key("z", modifiers: control)
        XCTAssertEqual(try text(screen, "other"), "abc def")
    }

    func testADropIntoAFieldWithLittleRoomTakesWhatFits() throws {
        let screen = try open("""
        TextField("Note", text: $note).id("note").fillWidth()
        TextField("Other", text: $other).limit(9).id("other").fillWidth()
        """)
        let end = try place(screen, "other", 4)
        XCTAssertTrue(screen.focus(on: "note"))
        try XCTUnwrap(screen.typing).select(4..<8)
        screen.frame(size, scale: 1, time: 0)
        drag(screen, try place(screen, "note", 5), to: end)
        XCTAssertEqual(try text(screen, "note"), "one two three")
        XCTAssertEqual(try text(screen, "other"), "abc twdef")
        XCTAssertEqual(try XCTUnwrap(screen.typing).edit.selected, "tw")
    }

    func testSecureAndDisabledFieldsNeitherGiveNorTake() throws {
        for options in [".secure()", ".disabled(true)", ".limit(7)", ".allow(\"[a-c]\")"] {
            let screen = try open("""
            TextField("Note", text: $note).id("note").fillWidth()
            TextField("Other", text: $other)\(options).id("other").fillWidth()
            """)
            XCTAssertTrue(screen.focus(on: "note"))
            let field = try XCTUnwrap(screen.typing)
            field.select(4..<8)
            screen.frame(size, scale: 1, time: 0)
            let start = try place(screen, "note", 5)
            drag(screen, start, to: CGPoint(x: start.x, y: try row(screen, "other")))
            XCTAssertEqual(try text(screen, "other"), "abc def", options)
            XCTAssertTrue(screen.typing?.element === field.element, options)
            XCTAssertEqual(field.edit.selection, 4..<8, options)
        }
        let (screen, field) = try secret()
        drag(screen, try place(screen, "note", 1), to: try place(screen, "note", 8))
        XCTAssertEqual(field.edit.selection, 1..<8)
        XCTAssertEqual(field.edit.text, "one two three")
    }

    func testTheCaretOfADropStaysBetweenLettersInBothDirections() throws {
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}", text = "ab \(family) שלום עולם end"
        let whole = text.reduce(into: (at: 0, seen: Set([0]))) { $0.at += $1.utf16.count; $0.seen.insert($0.at) }.seen
        for options in ["", ".lineLimit(4)"] {
            let (screen, field) = try note(options, text: text, selecting: 0..<2)
            let e = try element(screen, "note"), rect = screen.window(e).bounds(CGRect(origin: .zero, size: e.frame.size)), start = try place(screen, "note", 1)
            var seen: Set<Int> = []
            let kept = field.edit.text
            // Each place the drop can take is read from where the text lands.
            for x in stride(from: rect.minX + 1, to: rect.maxX, by: 2) {
                drag(screen, start, to: CGPoint(x: x, y: start.y))
                let landed = (field.edit.text as NSString).range(of: "ab").location
                if field.edit.text != kept {
                    seen.insert(landed + 2)
                    screen.key("z", modifiers: control)
                    screen.frame(size, scale: 1, time: 0)
                }
                field.select(0..<2)
                screen.frame(size, scale: 1, time: 0)
            }
            XCTAssertTrue(seen.isSubset(of: whole), "\(seen.subtracting(whole))")
            XCTAssertGreaterThan(seen.count, 12)
            drag(screen, start, to: CGPoint(x: rect.maxX - 1, y: start.y))
            XCTAssertEqual(field.edit.text, " \(family) שלום עולם endab")
        }
    }

    func testExternalTextShowsDropCaretAndDropsIntoFieldsAsOneUndoStep() throws {
        for (body, dropped, expected, selected) in [
            ("TextField(\"Note\", text: $note).id(\"note\").fillWidth()", "big ", "one big two three", "big "),
            ("TextField(\"Note\", text: $note).lineLimit(4).id(\"note\").fillWidth()", "a\nb ", "one a\nb two three", "a\nb "),
            ("SearchField(\"Find\", text: $note).id(\"note\").fillWidth()", "a\nb ", "one a b two three", "a b "),
        ] {
            let screen = try open(body)
            let spot = try place(screen, "note", 4)
            screen.carry(DraggedContent(text: ""))
            screen.dragFiles(to: spot)
            screen.dragFiles(to: nil)
            screen.carry(DraggedContent(text: dropped))
            XCTAssertTrue(screen.dropFiles(at: spot), body)
            XCTAssertEqual(try text(screen, "note"), expected, body)
            let field = try XCTUnwrap(screen.typing)
            XCTAssertEqual(field.edit.selected, selected, body)
            XCTAssertEqual(field.edit.undoDepth, 1, body)
            screen.key("z", modifiers: control)
            XCTAssertEqual(try text(screen, "note"), "one two three", body)
        }
        // A people field takes the drop through the page, which shows the place itself.
        let people = try open("TokenField(\"To\", text: $note, tokens: []).id(\"note\").fillWidth()")
        let spot = try place(people, "note", 4)
        people.carry(DraggedContent(text: "big "))
        XCTAssertTrue(people.dropFiles(at: spot))
        XCTAssertEqual(try text(people, "note"), "one big two three")
        let typed = try XCTUnwrap(people.typedField)
        XCTAssertEqual([typed.anchor, typed.caret].sorted(), [4, 8])
        people.key("z", modifiers: control)
        XCTAssertEqual(try text(people, "note"), "one two three")
        for options in [".secure()", ".disabled(true)", ".limit(7)", ".allow(\"[a-c]\")"] {
            let screen = try open("TextField(\"Other\", text: $other)\(options).id(\"other\").fillWidth()")
            let spot = CGPoint(x: 40, y: try row(screen, "other"))
            screen.carry(DraggedContent(text: "xyz"))
            XCTAssertFalse(screen.dropFiles(at: spot), options)
            XCTAssertEqual(try text(screen, "other"), "abc def", options)
        }
    }
}
