import AppKit
import XCTest
import LoomCompiler
import LoomCore
@testable import LoomUI

final class SearchTests: XCTestCase {
    func run(_ seconds: Double) {
        RunLoop.current.run(until: Date().addingTimeInterval(seconds))
    }

    func make() -> (NSWindow, LoomSearchField) {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 100), styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSView(frame: NSRect(x: 0, y: 0, width: 400, height: 100))
        let image = CGContext(data: nil, width: 24, height: 24, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!.makeImage()!
        let clear = CGContext(data: nil, width: 26, height: 26, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!.makeImage()!
        let style = LoomSearchField.Style(background: CGColor(gray: 0.9, alpha: 1), searchImage: image, clearImage: clear, placeholder: "Search", textColor: .black, placeholderColor: .gray)
        let view = LoomSearchField(frame: NSRect(x: 10, y: 10, width: 300, height: 30), style: style)
        window.contentView!.addSubview(view.slot.view)
        return (window, view)
    }

    func testFieldCommandsAreNamed() {
        let (window, field) = make()
        defer { window.close() }
        var commands: [LoomFieldCommand] = []
        field.onEditCommand = { commands.append($0); return true }
        for selector in [#selector(NSResponder.cancelOperation(_:)), #selector(NSResponder.deleteBackward(_:)), #selector(NSResponder.insertNewline(_:))] {
            XCTAssertTrue(field.textView(field.textInput, doCommandBy: selector))
        }
        XCTAssertEqual(commands, [.cancel, .deleteBackward, .submit])
    }

    func testVisualSearchSelectionAndComposedCharacters() throws {
        guard #available(macOS 27.0, *) else { throw XCTSkip() }
        let (window, field) = make()
        defer { window.close() }
        let input = field.textInput
        field.setString("שָׁלוֹם")
        let storage = try XCTUnwrap(input.textStorage)
        XCTAssertEqual((storage.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle)?.alignment, .right)
        let first = (input.string as NSString).rangeOfComposedCharacterSequence(at: 0)
        input.setSelectedRange(NSRange(location: 0, length: 0))
        func move(_ selector: Selector) {
            XCTAssertTrue(field.textView(input, doCommandBy: selector))
        }
        move(#selector(NSResponder.moveLeftAndModifySelection(_:)))
        XCTAssertEqual(input.selectedRange(), first)
        move(#selector(NSResponder.moveLeftAndModifySelection(_:)))
        XCTAssertGreaterThan(input.selectedRange().length, first.length)
        move(#selector(NSResponder.moveRightAndModifySelection(_:)))
        XCTAssertEqual(input.selectedRange(), first)
        move(#selector(NSResponder.moveRight(_:)))
        XCTAssertEqual(input.selectedRange(), NSRange(location: 0, length: 0))
        move(#selector(NSResponder.moveLeft(_:)))
        XCTAssertEqual(input.selectedRange().location, first.length)
        field.setString("abc אבג def")
        input.setSelectedRange(NSRange(location: 0, length: 0))
        var stops = [0]
        for _ in 0..<storage.length {
            move(#selector(NSResponder.moveRight(_:)))
            stops.append(input.selectedRange().location)
        }
        XCTAssertEqual(stops.last, storage.length)
        XCTAssertTrue(zip(stops, stops.dropFirst()).contains(where: { $0 > $1 }))
        field.setString("abc")
        XCTAssertFalse(field.textView(input, doCommandBy: #selector(NSResponder.moveLeft(_:))))
    }

    func testIdleCentresThePlaceholderAndFocusSlidesTheEditorWithIt() throws {
        let (w, v) = make()
        let idle = v.holder.frame
        XCTAssertEqual(idle.minX, ((300 - idle.width) / 2).rounded())
        XCTAssertEqual(v.clear.frame, v.clearFrame(scale: v.scale))
        XCTAssertEqual(v.clearFrame(scale: 2), NSRect(x: 277, y: 8.5, width: 13, height: 13))
        XCTAssertEqual(v.clearFrame(scale: 1), NSRect(x: 277, y: 9, width: 13, height: 13))
        XCTAssertTrue(v.clear.isHidden)
        var states: [LoomSearchField.State] = []
        v.onState = { state, _, _ in states.append(state) }
        v.change(state: .focus, animated: true)
        XCTAssertEqual(v.holder.frame.minX, 10)
        let promptSlide = try XCTUnwrap(v.holder.animation(forKey: "search.slide") as? CABasicAnimation)
        let editorSlide = try XCTUnwrap(v.input?.layer?.animation(forKey: "search.slide") as? CABasicAnimation)
        for slide in [promptSlide, editorSlide] {
            XCTAssertEqual(slide.keyPath, "transform.translation.x")
            XCTAssertEqual(slide.fromValue as? CGFloat, idle.minX - v.holder.frame.minX)
            XCTAssertEqual(slide.toValue as? CGFloat, 0)
            XCTAssertEqual(slide.duration, 0.2, accuracy: 0.0001)
            XCTAssertEqual(slide.timingFunction, CAMediaTimingFunction(name: .easeOut))
        }
        let fade = v.clear.animation(forKey: "opacity") as? CASpringAnimation
        XCTAssertEqual(fade?.mass, 3)
        XCTAssertEqual(Double(fade?.duration ?? 0) / Double(fade?.speed ?? 1), 0.3, accuracy: 0.0001)
        XCTAssertFalse(v.clear.isHidden)
        XCTAssertEqual(v.scroll?.frame, NSRect(x: 33, y: 7, width: 239, height: 21))
        v.cancel(false)
        XCTAssertNil(v.input?.layer?.animation(forKey: "search.slide"))
        XCTAssertEqual(states, [.focus, .none])
        XCTAssertEqual(v.holder.frame, idle)
        w.close()
    }

    func testHostPrimaryPointerCanConsumeControlClickBeforeTheDefaultMenu() throws {
        let document = try Document(data: LoomCompiler.compile("""
        Rect().frame(width: 80, height: 30).fill(.text).onMenu { emit("menu") }
        """).encoded())
        let (window, _) = make()
        defer { window.close() }
        let view = LoomView(document: document, frame: CGRect(x: 0, y: 0, width: 80, height: 30))
        window.contentView = view
        view.updateNow()
        var events: [String] = []
        view.onEmit = { action, _ in events.append(action) }
        let point = CGPoint(x: 20, y: 15)

        func controlClick() throws {
            for type in [NSEvent.EventType.leftMouseDown, .leftMouseDragged, .leftMouseUp] {
                let event = try XCTUnwrap(NSEvent.mouseEvent(with: type, location: view.convert(point, to: nil), modifierFlags: [.control],
                                                            timestamp: 0, windowNumber: window.windowNumber, context: nil,
                                                            eventNumber: 1, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 1))
                switch type {
                case .leftMouseDown: view.mouseDown(with: event)
                case .leftMouseDragged: view.mouseDragged(with: event)
                default: view.mouseUp(with: event)
                }
            }
        }

        try controlClick()
        XCTAssertEqual(events, ["menu"])
        view.onHostPrimaryPointer = { _, _ in false }
        try controlClick()
        XCTAssertEqual(events, ["menu", "menu"])
        var intercepted: [NSEvent.EventType] = []
        view.onHostPrimaryPointer = { event, location in
            XCTAssertTrue(event.modifierFlags.contains(.control))
            XCTAssertEqual(location, point)
            intercepted.append(event.type)
            return true
        }
        try controlClick()
        XCTAssertEqual(events, ["menu", "menu"])
        XCTAssertEqual(intercepted, [.leftMouseDown, .leftMouseDragged, .leftMouseUp])
    }

    func testTextHidesThePlaceholderAndClearSearchEmptiesBeforeClosing() {
        let (w, v) = make()
        var texts: [String] = []
        v.onText = { texts.append($0) }
        v.change(state: .focus, animated: false)
        v.setString("hello\n")
        XCTAssertEqual(v.query, "hello")
        XCTAssertTrue(v.placeholder.isHidden)
        v.cancelSearch()
        XCTAssertEqual(v.query, "")
        XCTAssertEqual(v.state, .focus)
        XCTAssertFalse(v.placeholder.isHidden)
        v.cancelSearch()
        XCTAssertEqual(v.state, .none)
        XCTAssertEqual(texts.last, "")
        w.close()
    }

    func testComposedTextHidesThePlaceholderUntilItIsCancelled() {
        let (w, v) = make()
        defer { w.close() }
        v.change(state: .focus, animated: false)
        let input = v.textInput
        let notFound = NSRange(location: NSNotFound, length: 0)
        input.setMarkedText("n", selectedRange: NSRange(location: 1, length: 0), replacementRange: notFound)
        XCTAssertTrue(v.placeholder.isHidden)
        input.setMarkedText("", selectedRange: NSRange(location: 0, length: 0), replacementRange: notFound)
        XCTAssertFalse(v.placeholder.isHidden)
    }

    func testComposedTextReachesTheDocumentChrome() throws {
        let document = try Document(data: LoomCompiler.compile("""
        state facts = [:]
        on searchChrome(value, animated) { facts = value }
        Rect().frame(width: 80, height: 30)
        """).encoded())
        let (w, styled) = make()
        defer { w.close() }
        let field = LoomSearchField(frame: styled.frame, style: styled.style, editorOnly: true)
        let presentation = field.makeLoomPresentation(document: document)
        func hasText() -> Value? {
            guard case let .record(facts)? = presentation.runtime.value(of: "facts") else { return nil }
            return facts["hasText"]
        }
        let notFound = NSRange(location: NSNotFound, length: 0)
        XCTAssertEqual(hasText(), .bool(false))
        field.textInput.setMarkedText("n", selectedRange: NSRange(location: 1, length: 0), replacementRange: notFound)
        XCTAssertEqual(hasText(), .bool(true))
        field.textInput.setMarkedText("", selectedRange: NSRange(location: 0, length: 0), replacementRange: notFound)
        XCTAssertEqual(hasText(), .bool(false))
    }

    func testEscapeClearsAndCloses() {
        let (w, v) = make()
        v.change(state: .focus, animated: false)
        v.setString("x")
        XCTAssertTrue(v.textView(v.input!, doCommandBy: #selector(NSResponder.cancelOperation(_:))))
        XCTAssertEqual(v.state, .none)
        XCTAssertEqual(v.query, "")
        w.close()
    }

    func testNewlinesAreRejected() {
        let (w, v) = make()
        v.change(state: .focus, animated: false)
        XCTAssertFalse(v.textView(v.input!, shouldChangeTextIn: NSRange(location: 0, length: 0), replacementString: "\n"))
        XCTAssertFalse(v.textView(v.input!, shouldChangeTextIn: NSRange(location: 0, length: 0), replacementString: " "))
        XCTAssertTrue(v.textView(v.input!, shouldChangeTextIn: NSRange(location: 0, length: 0), replacementString: "a"))
        w.close()
    }

    func testTheInputIsAHiddenTextKit1ViewCreatedWhenTheFieldIsInstalled() {
        let (w, v) = make()
        let field = LoomSearchField(frame: NSRect(x: 0, y: 0, width: 300, height: 30), style: v.style)
        XCTAssertNil(field.input)
        XCTAssertNotNil(v.input)
        XCTAssertTrue(v.scroll?.isHidden == true)
        if #available(macOS 12.0, *) { XCTAssertNil(v.input?.textLayoutManager) }
        w.close()
    }

    func testLoadingShowsTheSpinnerInPlaceOfClearOnlyWhileFocused() {
        let (w, v) = make()
        v.isLoading = true
        XCTAssertTrue(v.spinner.isHidden)
        v.change(state: .focus, animated: false)
        v.setString("abc")
        XCTAssertFalse(v.spinner.isHidden)
        XCTAssertTrue(v.clear.isHidden)
        XCTAssertNotNil(v.spinner.animation(forKey: "spin"))
        XCTAssertEqual(v.spinner.frame, NSRect(x: 274, y: 6, width: 18, height: 18))
        v.isLoading = false
        XCTAssertTrue(v.spinner.isHidden)
        XCTAssertNil(v.spinner.animation(forKey: "spin"))
        XCTAssertFalse(v.clear.isHidden)
        v.isLoading = true
        v.cancel(false)
        XCTAssertTrue(v.spinner.isHidden)
        XCTAssertTrue(v.clear.isHidden)
        w.close()
    }

    func testClickingTheSpinnerClearsTheQuery() {
        let (w, v) = make()
        v.change(state: .focus, animated: false)
        v.setString("abc")
        v.isLoading = true
        let p = v.slot.view.convert(NSPoint(x: v.spinnerFrame.midX, y: v.spinnerFrame.midY), to: nil)
        let down = NSEvent.mouseEvent(with: .leftMouseDown, location: p, modifierFlags: [], timestamp: 0, windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
        let up = NSEvent.mouseEvent(with: .leftMouseUp, location: p, modifierFlags: [], timestamp: 0, windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 0)!
        v.slot.view.mouseDown(with: down)
        v.slot.view.mouseUp(with: up)
        XCTAssertEqual(v.query, "")
        XCTAssertEqual(v.state, .focus)
        w.close()
    }

    func testSnapshotsFollowStateQueryAndResponder() {
        let (w, v) = make()
        var snapshots: [LoomSearchField.Snapshot] = []
        v.onSnapshot = { snapshots.append($0) }
        v.change(state: .focus, animated: false)
        v.setString(" hi ")
        v.setString(" hi ")
        v.cancel(false)
        XCTAssertEqual(snapshots.map(\.state), [.focus, .focus, .none])
        XCTAssertEqual(snapshots.map(\.query), ["", "hi", ""])
        XCTAssertEqual(snapshots.map(\.responder), [true, true, false])
        XCTAssertEqual(v.snapshot, LoomSearchField.Snapshot(state: .none, query: "", responder: false))
        w.close()
    }

    func testResigningAnEmptyFieldClosesItAndReportsTheResponder() {
        let (w, v) = make()
        var responder: [Bool] = []
        v.onResponder = { responder.append($0) }
        w.makeFirstResponder(v.input!)
        XCTAssertEqual(v.state, .focus)
        w.makeFirstResponder(nil)
        XCTAssertEqual(v.state, .none)
        XCTAssertEqual(responder, [true, false])
        w.makeFirstResponder(v.input!)
        v.setString("q")
        w.makeFirstResponder(nil)
        XCTAssertEqual(v.state, .focus)
        w.close()
    }

    func testClickingTheMagnifierRefocusesANonemptyField() throws {
        let (window, search) = make()
        defer { window.close() }
        let input = try XCTUnwrap(search.input)
        let point = search.slot.view.convert(NSPoint(x: search.holder.frame.midX, y: search.holder.frame.midY), to: nil)

        func click(_ point: NSPoint) throws {
            let down = try XCTUnwrap(NSEvent.mouseEvent(with: .leftMouseDown, location: point, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
            let up = try XCTUnwrap(NSEvent.mouseEvent(with: .leftMouseUp, location: point, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 2, clickCount: 1, pressure: 0))
            search.slot.view.mouseDown(with: down)
            search.slot.view.mouseUp(with: up)
        }

        try click(point)
        XCTAssertTrue(window.firstResponder === input)
        search.setString("bridge")
        let other = NSTextView(frame: NSRect(x: 0, y: 0, width: 100, height: 24))
        window.contentView?.addSubview(other)
        XCTAssertTrue(window.makeFirstResponder(other))
        XCTAssertEqual(search.state, .focus)
        XCTAssertFalse(search.isResponder)

        let magnifier = search.slot.view.convert(NSPoint(x: search.holder.frame.minX + 8, y: search.holder.frame.midY), to: nil)
        try click(magnifier)
        XCTAssertTrue(window.firstResponder === input)
        XCTAssertTrue(search.isResponder)
        XCTAssertEqual(search.query, "bridge")

        let clear = search.slot.view.convert(NSPoint(x: search.clear.frame.midX, y: search.clear.frame.midY), to: nil)
        try click(clear)
        XCTAssertEqual(search.query, "")
    }

    func testScrollWheelGoesToTheHostWhenSet() {
        let (w, v) = make()
        var scrolled = 0
        v.onScroll = { _ in scrolled += 1 }
        let event = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: 3, wheel2: 0, wheel3: 0).flatMap(NSEvent.init(cgEvent:))!
        v.slot.view.scrollWheel(with: event)
        XCTAssertEqual(scrolled, 1)
        w.close()
    }

    func testSettingTheValueThroughAccessibilityRunsTheSearchWithNewlinesAsSpaces() throws {
        let (w, v) = make()
        var texts: [String] = []
        var states: [LoomSearchField.State] = []
        v.onText = { texts.append($0) }
        v.onState = { state, _, _ in states.append(state) }
        XCTAssertTrue(v.accessibilityShowsField)
        XCTAssertTrue(v.accessibilityField.isAccessibilitySelectorAllowed(#selector(NSView.setAccessibilityValue(_:))))
        v.accessibilityField.setAccessibilityValue("folders")
        XCTAssertEqual(states, [.focus])
        XCTAssertEqual(v.query, "folders")
        XCTAssertEqual(texts.last, "folders")
        XCTAssertFalse(v.accessibilityShowsField)
        let input = try XCTUnwrap(v.input)
        input.setAccessibilityValue("pass\ncode")
        XCTAssertEqual(input.string, "pass code")
        XCTAssertEqual(texts.last, "pass code")
        input.accessibilitySetValue("lock", forAttribute: .value)
        XCTAssertEqual(texts.last, "lock")
        v.accessibilityField.setAccessibilityValue(NSAttributedString(string: "a\nb\n"))
        XCTAssertEqual(input.string, "a b ")
        XCTAssertEqual(texts.last, "a b")
        XCTAssertEqual(input.accessibilityRole(), .textField)
        XCTAssertEqual(input.accessibilitySubrole(), .searchField)
        w.close()
    }

    func testSettingTheValueOnAnUnfocusedInputRunsTheSearch() {
        let (w, v) = make()
        var texts: [String] = []
        v.onText = { texts.append($0) }
        v.textInput.setAccessibilityValue("pass\ncode")
        XCTAssertEqual(v.query, "pass code")
        XCTAssertEqual(texts, ["pass code"])
        w.close()
    }

    func testAccessibilityFocusOpensAnIdleField() {
        let (w, v) = make()
        v.accessibilityField.setAccessibilityFocused(true)
        XCTAssertEqual(v.state, .focus)
        w.close()
    }

    func testPasteTurnsNewlinesIntoSpacesAtTheSelection() throws {
        let (w, v) = make()
        let saved = NSPasteboard.general.string(forType: .string)
        defer {
            NSPasteboard.general.clearContents()
            if let saved { NSPasteboard.general.setString(saved, forType: .string) }
        }
        var texts: [String] = []
        v.onText = { texts.append($0) }
        v.change(state: .focus, animated: false)
        v.setString("abcd")
        let input = try XCTUnwrap(v.input)
        input.setSelectedRange(NSRange(location: 1, length: 2))
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString("x\ny", forType: .string)
        input.paste(nil)
        XCTAssertEqual(v.query, "ax yd")
        XCTAssertEqual(texts.last, "ax yd")
        XCTAssertEqual(input.selectedRange(), NSRange(location: 4, length: 0))
        w.close()
    }

    func testWindowsLineBreaksBecomeSpaces() {
        let (w, v) = make()
        var texts: [String] = []
        v.onText = { texts.append($0) }
        v.change(state: .focus, animated: false)
        v.setString("one\r\ntwo")
        XCTAssertEqual(v.query, "one two")
        XCTAssertEqual(texts.last, "one two")
        w.close()
    }

    func testTokensShiftTheTextAndKeepAnEmptyFieldOpen() throws {
        let (w, v) = make()
        v.change(state: .focus, animated: false)
        let scroll = try XCTUnwrap(v.scroll?.frame)
        let placeholder = v.placeholder.frame
        v.tokensWidth = 40
        XCTAssertEqual(v.scroll?.frame.minX, scroll.minX + 40)
        XCTAssertEqual(v.placeholder.frame.minX, placeholder.minX + 40)
        v.hasTokens = true
        XCTAssertFalse(v.isEmpty)
        v.textDidEndEditing(Notification(name: NSText.didEndEditingNotification))
        XCTAssertEqual(v.state, .focus)
        v.hasTokens = false
        v.textDidEndEditing(Notification(name: NSText.didEndEditingNotification))
        XCTAssertEqual(v.state, .none)
        w.close()
    }

    func testHiddenClearAndCancelHandler() {
        let (w, v) = make()
        v.change(state: .focus, animated: false)
        XCTAssertFalse(v.clear.isHidden)
        v.isClearHidden = true
        XCTAssertTrue(v.clear.isHidden)
        v.isClearHidden = false
        XCTAssertFalse(v.clear.isHidden)
        var cancels = 0
        v.onCancel = { cancels += 1 }
        v.setString("x")
        let p = v.slot.view.convert(NSPoint(x: v.clear.frame.midX, y: v.clear.frame.midY), to: nil)
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            let event = NSEvent.mouseEvent(with: type, location: p, modifierFlags: [], timestamp: 0, windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
            if type == .leftMouseDown { v.slot.view.mouseDown(with: event) } else { v.slot.view.mouseUp(with: event) }
        }
        XCTAssertEqual(cancels, 1)
        XCTAssertEqual(v.query, "x")
        w.close()
    }

    func testAnimatedResizeSlidesTheBackgroundAndClear() throws {
        let (w, v) = make()
        v.change(state: .focus, animated: false)
        v.setSize(NSSize(width: 200, height: 30), animated: true)
        XCTAssertEqual(v.frame.size, NSSize(width: 200, height: 30))
        XCTAssertEqual(v.clear.frame.minX, 200 - 10 - 13)
        let bounds = try XCTUnwrap(v.layer.animation(forKey: "search.resize.bounds") as? CABasicAnimation)
        XCTAssertEqual((bounds.fromValue as? NSValue)?.rectValue.width, 300)
        XCTAssertEqual(bounds.duration, 0.2, accuracy: 0.0001)
        XCTAssertNotNil(v.clear.animation(forKey: "search.resize.position"))
        v.setSize(NSSize(width: 250, height: 30), animated: false)
        XCTAssertEqual(v.clear.frame.minX, 250 - 10 - 13)
        w.close()
    }

    func testTheClearButtonIsAnAccessibleButtonWhileShown() throws {
        let (w, v) = make()
        XCTAssertFalse((v.slot.view.accessibilityChildren() ?? []).contains { $0 is LoomSearchClearElement })
        v.clearAccessibilityLabel = "Clear"
        v.change(state: .focus, animated: false)
        v.setString("hello")
        let clear = try XCTUnwrap((v.slot.view.accessibilityChildren() ?? []).compactMap { $0 as? LoomSearchClearElement }.first)
        XCTAssertEqual(clear.accessibilityRole(), .button)
        XCTAssertEqual(clear.accessibilityLabel(), "Clear")
        XCTAssertEqual(clear.accessibilityFrame().size, v.clear.frame.size)
        var cancels = 0
        v.onCancel = { cancels += 1 }
        XCTAssertTrue(clear.accessibilityPerformPress())
        XCTAssertEqual(cancels, 1)
        v.onCancel = nil
        XCTAssertTrue(clear.accessibilityPerformPress())
        XCTAssertEqual(v.query, "")
        v.isClearHidden = true
        XCTAssertFalse((v.slot.view.accessibilityChildren() ?? []).contains { $0 is LoomSearchClearElement })
        w.close()
    }

    func testTheInputLabelFollowsThePlaceholder() throws {
        let (w, v) = make()
        let input = try XCTUnwrap(v.input)
        XCTAssertEqual(input.accessibilityLabel(), "Search")
        var style = v.style
        style.placeholder = "Suche"
        v.style = style
        XCTAssertEqual(input.accessibilityLabel(), "Suche")
        XCTAssertEqual(input.accessibilityPlaceholderValue(), "Suche")
        XCTAssertEqual(v.accessibilityField.accessibilityLabel(), "Suche")
        w.close()
    }

    func testWhileLoadingTheClearElementCoversTheSpinnerAndCancels() throws {
        let (w, v) = make()
        v.clearAccessibilityLabel = "Clear"
        v.change(state: .focus, animated: false)
        v.setString("hello")
        v.isLoading = true
        XCTAssertTrue(v.clear.isHidden)
        XCTAssertFalse(v.spinner.isHidden)
        let clear = try XCTUnwrap((v.slot.view.accessibilityChildren() ?? []).compactMap { $0 as? LoomSearchClearElement }.first)
        XCTAssertEqual(clear.accessibilityLabel(), "Clear")
        XCTAssertEqual(clear.accessibilityFrame().size, v.spinner.frame.size)
        var cancels = 0
        v.onCancel = { cancels += 1 }
        XCTAssertTrue(clear.accessibilityPerformPress())
        XCTAssertEqual(cancels, 1)
        v.isLoading = false
        v.cancel(false)
        XCTAssertFalse((v.slot.view.accessibilityChildren() ?? []).contains { $0 is LoomSearchClearElement })
        w.close()
    }

    func document(_ body: String, decls: String = "state q = \"\"") throws -> (NSWindow, LoomView) {
        let document = try Document(data: LoomCompiler.compile("""
        \(decls)
        \(body)
        """).encoded())
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 100), styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let view = LoomView(document: document, frame: CGRect(x: 0, y: 0, width: 400, height: 100))
        window.contentView = view
        view.updateNow()
        return (window, view)
    }

    static let fieldPage = "ZStack(alignment: .topLeading) { SearchField(\"Search\", text: $q).id(\"q\").frame(width: 300, height: 30).margin(leading: 20, top: 30) }.frame(width: 400, height: 100)"

    func click(_ view: LoomView, _ window: NSWindow, at point: CGPoint) throws {
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            let event = try XCTUnwrap(NSEvent.mouseEvent(with: type, location: view.convert(point, to: nil), modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber,
                                                        context: nil, eventNumber: 1, clickCount: 1, pressure: type == .leftMouseDown ? 1 : 0))
            if type == .leftMouseDown { view.mouseDown(with: event) } else { view.mouseUp(with: event) }
        }
    }

    func testADocumentSearchFieldDrawsItsChromeInTheElementLayerAndHostsOnlyTheTextView() throws {
        let (window, view) = try document(Self.fieldPage)
        defer { window.close() }
        let element = try XCTUnwrap(view.element(id: "q"))
        let field = try XCTUnwrap(view.searchField(for: element))
        XCTAssertTrue(field.layer.superlayer === element.renderObject as? CALayer)
        XCTAssertEqual(field.layer.frame, CGRect(x: 0, y: 0, width: 300, height: 30))
        XCTAssertEqual(field.frame, view.rect(of: element))
        let native = try XCTUnwrap(view.nativeView(for: element) as? NSClipView)
        XCTAssertTrue(native.documentView === field.input)
        XCTAssertTrue(native.superview === view)
        XCTAssertTrue(native.isHidden)
        XCTAssertFalse(view.subviews.contains { ($0 as? LoomNativeContainerView)?.search != nil })
        field.change(state: .focus, animated: false)
        XCTAssertFalse(native.isHidden)
        XCTAssertEqual(native.frame, field.hostRect(field.inputFrame))
        XCTAssertEqual(native.frame.minX, 20 + 33)
    }

    func testPressingADocumentFieldFocusesItAndItsClearButtonEmptiesTheQuery() throws {
        let (window, view) = try document(Self.fieldPage)
        defer { window.close() }
        let element = try XCTUnwrap(view.element(id: "q"))
        let field = try XCTUnwrap(view.searchField(for: element))
        let frame = view.rect(of: element)
        try click(view, window, at: CGPoint(x: frame.minX + field.holder.frame.midX, y: frame.midY))
        XCTAssertEqual(field.state, .focus)
        XCTAssertTrue(window.firstResponder === field.input)
        field.setString("bridge")
        view.updateNow()
        XCTAssertEqual(view.runtime.value(of: "q"), .string("bridge"))
        let clear = field.hostRect(field.clear.frame)
        try click(view, window, at: CGPoint(x: clear.midX, y: clear.midY))
        XCTAssertEqual(field.query, "")
        XCTAssertEqual(field.state, .focus)
    }

    func testDisablingSearchEndsEditingAndPreservesTheQueryUntilReenabled() throws {
        let (window, view) = try document("""
        SearchField("Search", text: $q).disabled(locked).id("q").frame(width: 300, height: 30)
        """, decls: "state q = \"\"\nstate locked = true")
        defer { window.close() }
        let element = try XCTUnwrap(view.element(id: "q"))
        let field = try XCTUnwrap(view.searchField(for: element))
        let ax = try XCTUnwrap(view.accessibilityChildren()?.compactMap { $0 as? LoomSearchAccessibility }.first)
        let frame = view.rect(of: element)
        let point = CGPoint(x: frame.minX + 12, y: frame.midY)
        try click(view, window, at: point)
        XCTAssertEqual(field.state, .none)
        XCTAssertFalse(ax.isAccessibilityEnabled())
        XCTAssertFalse(ax.accessibilityPerformPress())
        ax.setAccessibilityValue("ignored")
        XCTAssertEqual(view.runtime.value(of: "q"), .string(""))

        view.runtime.set("locked", .bool(false))
        view.updateNow()
        try click(view, window, at: point)
        XCTAssertTrue(window.firstResponder === field.input)
        field.setString("bridge")
        view.updateNow()
        let clear = field.hostRect(field.clear.frame)
        view.runtime.set("locked", .bool(true))
        view.updateNow()
        XCTAssertFalse(window.firstResponder === field.input)
        XCTAssertFalse(field.textInput.isEditable)
        field.focus(animated: false)
        XCTAssertEqual(field.query, "bridge")
        try click(view, window, at: CGPoint(x: clear.midX, y: clear.midY))
        XCTAssertEqual(field.query, "bridge")
        XCTAssertEqual(view.runtime.value(of: "q"), .string("bridge"))

        view.runtime.set("locked", .bool(false))
        view.updateNow()
        try click(view, window, at: point)
        XCTAssertTrue(field.textInput.isEditable)
        XCTAssertTrue(window.firstResponder === field.input)
    }

    func testDisablingSearchFinishesCompositionWithAMatchingBinding() throws {
        let (window, view) = try document("""
        SearchField("Search", text: $q).disabled(locked).id("q")
        """, decls: "state q = \"\"\nstate locked = false")
        defer { window.close() }
        let input = try XCTUnwrap(view.textInputResponder(id: "q") as? NSTextView)
        XCTAssertTrue(view.focusField(id: "q"))
        input.insertText("a", replacementRange: input.selectedRange())
        input.setMarkedText("k", selectedRange: NSRange(location: 1, length: 0), replacementRange: input.selectedRange())
        XCTAssertTrue(input.hasMarkedText())
        view.runtime.set("locked", .bool(true))
        view.updateNow()
        XCTAssertFalse(input.hasMarkedText())
        XCTAssertTrue(input.string.hasPrefix("a"))
        XCTAssertEqual(view.runtime.value(of: "q"), .string(input.string))
    }

    func testDisablingSearchCancelsAPressEvenIfReenabledBeforeRelease() throws {
        let (window, view) = try document("""
        SearchField("Search", text: $q).disabled(locked).id("q")
        """, decls: "state q = \"\"\nstate locked = false")
        defer { window.close() }
        let element = try XCTUnwrap(view.element(id: "q"))
        let field = try XCTUnwrap(view.searchField(for: element))
        let frame = view.rect(of: element)
        let point = CGPoint(x: frame.midX, y: frame.midY)
        XCTAssertTrue(view.searchFieldMouseDown(point))
        for locked in [true, false] {
            view.runtime.set("locked", .bool(locked))
            view.updateNow()
        }
        _ = view.searchFieldMouseUp(point)
        XCTAssertEqual(field.state, .none)
        XCTAssertFalse(window.firstResponder === field.input)
    }

    func testVoiceOverSeesAnIdleDocumentFieldAsASearchFieldAndTheTextViewOnceFocused() throws {
        let (window, view) = try document(Self.fieldPage)
        defer { window.close() }
        let element = try XCTUnwrap(view.element(id: "q"))
        let field = try XCTUnwrap(view.searchField(for: element))
        let idle = view.accessibilityChildren() ?? []
        let ax = try XCTUnwrap(idle.compactMap { $0 as? LoomSearchAccessibility }.first)
        XCTAssertEqual(ax.accessibilityRole(), .textField)
        XCTAssertEqual(ax.accessibilitySubrole(), .searchField)
        XCTAssertEqual(ax.accessibilityLabel(), "Search")
        XCTAssertTrue(ax.accessibilityParent() as AnyObject? === view)
        XCTAssertTrue(ax.accessibilityPerformPress())
        XCTAssertEqual(field.state, .focus)
        field.clearAccessibilityLabel = "Clear"
        field.setString("hello")
        let focused = view.accessibilityChildren() ?? []
        XCTAssertFalse(focused.contains { $0 is LoomSearchAccessibility })
        XCTAssertTrue(focused.contains { ($0 as AnyObject) === field.scroll })
        let clear = try XCTUnwrap(focused.compactMap { $0 as? LoomSearchClearElement }.first)
        XCTAssertEqual(clear.accessibilityFrame().size, field.clear.frame.size)
        XCTAssertTrue(clear.accessibilityPerformPress())
        XCTAssertEqual(field.query, "")
    }

    func testRemovingADocumentFieldDetachesItsLayerAndClosesTheEmptySearch() throws {
        let (window, view) = try document("ZStack { if show { SearchField(\"Search\", text: $q).id(\"q\").frame(width: 300, height: 30) } }.frame(width: 400, height: 100)",
                                          decls: "state q = \"\"\nstate show = true")
        defer { window.close() }
        let element = try XCTUnwrap(view.element(id: "q"))
        let field = try XCTUnwrap(view.searchField(for: element))
        let scroll = try XCTUnwrap(field.scroll)
        field.change(state: .focus, animated: false)
        XCTAssertTrue(window.firstResponder === field.input)
        view.runtime.set("show", .bool(false))
        view.updateNow()
        XCTAssertNil(field.layer.superlayer)
        XCTAssertNil(scroll.superview)
        XCTAssertNil(field.host)
        XCTAssertEqual(field.state, .none)
        XCTAssertFalse(window.firstResponder === field.input)
    }
}

