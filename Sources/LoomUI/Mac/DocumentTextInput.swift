import AppKit
import LoomCore

public protocol LoomDocumentTextInput: AnyObject {
    var selection: NSRange { get }
    var markedRange: NSRange { get }
    var markedAttributes: [NSAttributedString.Key] { get }
    var undoManager: UndoManager? { get }
    var accessibility: LoomEditorAccessibility { get }
    func insert(_ text: String, replacing range: NSRange)
    func mark(_ text: String, selecting selection: NSRange, replacing range: NSRange)
    func unmark()
    func substring(in proposedRange: NSRange) -> (text: NSAttributedString, range: NSRange)?
    func rect(for proposedRange: NSRange) -> (rect: NSRect, range: NSRange)?
    func index(at point: NSPoint) -> Int
    func setAccessibilityLabel(_ label: String?)
    func accessibilitySelect(_ range: NSRange)
    func accessibilityRange(at point: NSPoint) -> NSRange
    func accessibilityRect(for range: NSRange) -> NSRect
    func handleKey(_ event: NSEvent) -> Bool
    func allowsCommand(_ action: Selector) -> Bool?
    func validateItem(_ item: NSValidatedUserInterfaceItem) -> Bool?
    var draggedTypes: [NSPasteboard.PasteboardType] { get }
    func dragOperation(_ info: NSDraggingInfo, at point: NSPoint) -> NSDragOperation?
    func performDrop(_ info: NSDraggingInfo, at point: NSPoint) -> Bool?
    func endDrag()
    func acceptsService(sendType: NSPasteboard.PasteboardType?, returnType: NSPasteboard.PasteboardType?) -> Bool
    func writeSelection(to pasteboard: NSPasteboard, types: [NSPasteboard.PasteboardType]) -> Bool
    func readSelection(from pasteboard: NSPasteboard) -> Bool
    func performCommand(_ action: Selector, sender: Any?) -> Bool
    func menu(for event: NSEvent) -> NSMenu?
    func acceptsFirstMouse(_ event: NSEvent?) -> Bool?
}

public extension LoomDocumentTextInput {
    func setAccessibilityLabel(_ label: String?) {}
    var markedAttributes: [NSAttributedString.Key] { [] }
    func handleKey(_ event: NSEvent) -> Bool { false }
    func validateItem(_ item: NSValidatedUserInterfaceItem) -> Bool? { nil }
    var draggedTypes: [NSPasteboard.PasteboardType] { [] }
    func dragOperation(_ info: NSDraggingInfo, at point: NSPoint) -> NSDragOperation? { nil }
    func performDrop(_ info: NSDraggingInfo, at point: NSPoint) -> Bool? { nil }
    func endDrag() {}
    func acceptsService(sendType: NSPasteboard.PasteboardType?, returnType: NSPasteboard.PasteboardType?) -> Bool { false }
    func writeSelection(to pasteboard: NSPasteboard, types: [NSPasteboard.PasteboardType]) -> Bool { false }
    func readSelection(from pasteboard: NSPasteboard) -> Bool { false }
    func menu(for event: NSEvent) -> NSMenu? { nil }
    func acceptsFirstMouse(_ event: NSEvent?) -> Bool? { nil }
}

extension LoomView: NSServicesMenuRequestor {
    public override func validRequestor(forSendType sendType: NSPasteboard.PasteboardType?, returnType: NSPasteboard.PasteboardType?) -> Any? {
        if let documentTextInput, documentTextInput.acceptsService(sendType: sendType, returnType: returnType) { return self }
        return super.validRequestor(forSendType: sendType, returnType: returnType)
    }

    public func writeSelection(to pboard: NSPasteboard, types: [NSPasteboard.PasteboardType]) -> Bool {
        documentTextInput?.writeSelection(to: pboard, types: types) ?? false
    }

    public func readSelection(from pboard: NSPasteboard) -> Bool {
        documentTextInput?.readSelection(from: pboard) ?? false
    }
}

extension LoomView: NSTextInputClient, NSUserInterfaceValidations {
    public override var inputContext: NSTextInputContext? {
        guard documentTextInput != nil else { return nil }
        if let documentInputContext { return documentInputContext }
        let context = NSTextInputContext(client: self)
        documentInputContext = context
        return context
    }

    public override var canBecomeKeyView: Bool {
        documentTextInput == nil ? super.canBecomeKeyView : acceptsFirstResponder
    }

    public override var undoManager: UndoManager? {
        documentTextInput?.undoManager ?? super.undoManager
    }

    public override func menu(for event: NSEvent) -> NSMenu? {
        documentTextInput?.menu(for: event) ?? super.menu(for: event)
    }

    public func insertText(_ string: Any, replacementRange: NSRange) {
        guard let text = Self.inputText(string) else { return }
        documentTextInput?.insert(text, replacing: replacementRange)
    }

    public func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        guard let text = Self.inputText(string) else { return }
        documentTextInput?.mark(text, selecting: selectedRange, replacing: replacementRange)
    }

    private static func inputText(_ raw: Any) -> String? {
        (raw as? String) ?? (raw as? NSAttributedString)?.string
    }

    public func unmarkText() { documentTextInput?.unmark() }
    public func hasMarkedText() -> Bool { markedRange().location != NSNotFound }
    public func markedRange() -> NSRange { documentTextInput?.markedRange ?? NSRange(location: NSNotFound, length: 0) }
    public func selectedRange() -> NSRange { documentTextInput?.selection ?? NSRange(location: NSNotFound, length: 0) }
    public func validAttributesForMarkedText() -> [NSAttributedString.Key] { documentTextInput?.markedAttributes ?? [] }

    public func attributedSubstring(forProposedRange range: NSRange, actualRange: NSRangePointer?) -> NSAttributedString? {
        guard let result = documentTextInput?.substring(in: range) else { return nil }
        actualRange?.pointee = result.range
        return result.text
    }

    public func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        guard let result = documentTextInput?.rect(for: range) else { return .zero }
        actualRange?.pointee = result.range
        return editorScreenRect(result.rect)
    }

    public func characterIndex(for screenPoint: NSPoint) -> Int {
        guard let documentTextInput else { return NSNotFound }
        guard let window else { return documentTextInput.selection.location }
        return documentTextInput.index(at: convert(window.convertPoint(fromScreen: screenPoint), from: nil))
    }

    public override func doCommand(by selector: Selector) {
        if documentTextInput?.performCommand(selector, sender: nil) == true { return }
        super.doCommand(by: selector)
    }

    public override func tryToPerform(_ action: Selector, with object: Any?) -> Bool {
        if documentTextInput?.performCommand(action, sender: object) == true { return true }
        return super.tryToPerform(action, with: object)
    }

    public func validateUserInterfaceItem(_ item: NSValidatedUserInterfaceItem) -> Bool {
        guard let action = item.action else { return false }
        guard let documentTextInput else { return true }
        return LoomDocumentTextInputPolicy.validationResult(documentTextInput.validateItem(item), allows: documentTextInput.allowsCommand(action))
    }

    @objc public func cut(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(cut(_:)), sender: sender) }
    @objc public func paste(_ sender: Any?) { _ = documentTextInput?.performCommand(NSSelectorFromString("paste:"), sender: sender) }
    @objc public func undo(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(undo(_:)), sender: sender) }
    @objc public func redo(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(redo(_:)), sender: sender) }

    static let documentTextInputActions = Set(LoomDocumentTextInputPolicy.requiredActionNames.map(NSSelectorFromString))

    static let documentTextInputOptionalActions = Set(LoomDocumentTextInputPolicy.optionalActionNames.map(NSSelectorFromString))

    @objc(delete:) public func deleteSelection(_ sender: Any?) { _ = documentTextInput?.performCommand(NSSelectorFromString("delete:"), sender: sender) }
    @objc public func pasteAsPlainText(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(pasteAsPlainText(_:)), sender: sender) }
    @objc public func toggleContinuousSpellChecking(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleContinuousSpellChecking(_:)), sender: sender) }
    @objc public func toggleGrammarChecking(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleGrammarChecking(_:)), sender: sender) }
    @objc public func toggleAutomaticSpellingCorrection(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleAutomaticSpellingCorrection(_:)), sender: sender) }
    @objc public func toggleAutomaticQuoteSubstitution(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleAutomaticQuoteSubstitution(_:)), sender: sender) }
    @objc public func toggleAutomaticDashSubstitution(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleAutomaticDashSubstitution(_:)), sender: sender) }
    @objc public func toggleAutomaticTextReplacement(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleAutomaticTextReplacement(_:)), sender: sender) }
    @objc public func checkSpelling(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(checkSpelling(_:)), sender: sender) }
    @objc public func showGuessPanel(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(showGuessPanel(_:)), sender: sender) }
    @objc public func ignoreSpelling(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(ignoreSpelling(_:)), sender: sender) }
    @objc public func changeSpelling(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(changeSpelling(_:)), sender: sender) }
    @objc public func toggleSmartInsertDelete(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleSmartInsertDelete(_:)), sender: sender) }
    @objc public func toggleAutomaticLinkDetection(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleAutomaticLinkDetection(_:)), sender: sender) }
    @objc public func toggleAutomaticDataDetection(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleAutomaticDataDetection(_:)), sender: sender) }
    @objc public func replaceQuotesInSelection(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(replaceQuotesInSelection(_:)), sender: sender) }
    @objc public func replaceDashesInSelection(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(replaceDashesInSelection(_:)), sender: sender) }
    @objc public func replaceTextInSelection(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(replaceTextInSelection(_:)), sender: sender) }
    @objc public func orderFrontSubstitutionsPanel(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(orderFrontSubstitutionsPanel(_:)), sender: sender) }
    @objc public func startSpeaking(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(startSpeaking(_:)), sender: sender) }
    @objc public func stopSpeaking(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(stopSpeaking(_:)), sender: sender) }
    public override func uppercaseWord(_ sender: Any?) {
        if documentTextInput?.performCommand(#selector(uppercaseWord(_:)), sender: sender) == true { return }
        passToNextResponder(#selector(uppercaseWord(_:)), sender: sender)
    }
    public override func lowercaseWord(_ sender: Any?) {
        if documentTextInput?.performCommand(#selector(lowercaseWord(_:)), sender: sender) == true { return }
        passToNextResponder(#selector(lowercaseWord(_:)), sender: sender)
    }
    public override func capitalizeWord(_ sender: Any?) {
        if documentTextInput?.performCommand(#selector(capitalizeWord(_:)), sender: sender) == true { return }
        passToNextResponder(#selector(capitalizeWord(_:)), sender: sender)
    }

    @objc public func toggleBoldface(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleBoldface(_:)), sender: sender) }
    @objc public func toggleItalics(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleItalics(_:)), sender: sender) }
    @objc public func toggleUnderline(_ sender: Any?) { _ = documentTextInput?.performCommand(#selector(toggleUnderline(_:)), sender: sender) }

    private func passToNextResponder(_ action: Selector, sender: Any?) {
        _ = nextResponder?.tryToPerform(action, with: sender)
    }

    public override func selectAll(_ sender: Any?) {
        if documentTextInput?.performCommand(#selector(selectAll(_:)), sender: sender) == true { return }
        passToNextResponder(#selector(selectAll(_:)), sender: sender)
    }

    public override func accessibilityIsIgnored() -> Bool {
        documentTextInput == nil ? super.accessibilityIsIgnored() : false
    }

    public override func accessibilityLabel() -> String? {
        documentTextInput?.accessibility.label ?? super.accessibilityLabel()
    }

    public override func setAccessibilityLabel(_ label: String?) {
        guard let documentTextInput else { super.setAccessibilityLabel(label); return }
        documentTextInput.setAccessibilityLabel(label)
    }

    public override func accessibilityPlaceholderValue() -> String? {
        documentTextInput?.accessibility.placeholder ?? super.accessibilityPlaceholderValue()
    }

    public override func accessibilityValue() -> Any? {
        documentTextInput?.accessibility.value ?? super.accessibilityValue()
    }

    public override func isAccessibilityFocused() -> Bool {
        documentTextInput == nil ? super.isAccessibilityFocused() : window?.firstResponder === self
    }

    public override func setAccessibilityFocused(_ focused: Bool) {
        guard documentTextInput != nil else { super.setAccessibilityFocused(focused); return }
        if focused { window?.makeFirstResponder(self) }
    }

    public override func accessibilityNumberOfCharacters() -> Int {
        documentTextInput?.accessibility.characterCount ?? super.accessibilityNumberOfCharacters()
    }

    public override func accessibilitySelectedTextRange() -> NSRange {
        documentTextInput?.accessibility.selection ?? super.accessibilitySelectedTextRange()
    }

    public override func setAccessibilitySelectedTextRange(_ range: NSRange) {
        guard let documentTextInput else { super.setAccessibilitySelectedTextRange(range); return }
        documentTextInput.accessibilitySelect(range)
    }

    public override func accessibilitySelectedText() -> String? {
        documentTextInput?.accessibility.selectedText ?? super.accessibilitySelectedText()
    }

    public override func accessibilityVisibleCharacterRange() -> NSRange {
        documentTextInput?.accessibility.visibleCharacterRange ?? super.accessibilityVisibleCharacterRange()
    }

    public override func accessibilityInsertionPointLineNumber() -> Int {
        guard let documentTextInput else { return super.accessibilityInsertionPointLineNumber() }
        return accessibilityLine(for: documentTextInput.accessibility.selection.location)
    }

    public override func accessibilityLine(for index: Int) -> Int {
        guard let documentTextInput else { return super.accessibilityLine(for: index) }
        return documentTextInput.accessibility.line(for: index)
    }

    public override func accessibilityRange(forLine line: Int) -> NSRange {
        guard let documentTextInput else { return super.accessibilityRange(forLine: line) }
        return documentTextInput.accessibility.range(forLine: line)
    }

    public override func accessibilityString(for range: NSRange) -> String? {
        guard let documentTextInput else { return super.accessibilityString(for: range) }
        return documentTextInput.accessibility.string(for: range)
    }

    public override func accessibilityAttributedString(for range: NSRange) -> NSAttributedString? {
        guard documentTextInput != nil else { return super.accessibilityAttributedString(for: range) }
        return accessibilityString(for: range).map { NSAttributedString(string: $0) }
    }

    public override func accessibilityRange(for index: Int) -> NSRange {
        guard let documentTextInput else { return super.accessibilityRange(for: index) }
        return documentTextInput.accessibility.characterRange(at: index)
    }

    public override func accessibilityRange(for point: NSPoint) -> NSRange {
        guard let documentTextInput else { return super.accessibilityRange(for: point) }
        guard let window else { return NSRange(location: NSNotFound, length: 0) }
        return documentTextInput.accessibilityRange(at: convert(window.convertPoint(fromScreen: point), from: nil))
    }

    public override func accessibilityFrame(for range: NSRange) -> NSRect {
        guard let documentTextInput else { return super.accessibilityFrame(for: range) }
        guard window != nil else { return .zero }
        return editorScreenRect(documentTextInput.accessibilityRect(for: range))
    }

    private func editorScreenRect(_ rect: NSRect) -> NSRect {
        guard let window else { return rect }
        return window.convertToScreen(convert(rect, to: nil))
    }
}

extension LoomView {
    func observeFocusedField(_ window: NSWindow?) {
        focusedFieldObservation = nil
        guard LoomDocumentEventBindingPolicy.shouldObserveFocusedField(
            hasWindow: window != nil,
            hasFocusedFieldSlot: runtime.document.slot(named: LoomView.focusedFieldSlot) != nil
        ), let window else { return }
        focusedFieldObservation = window.observe(\.firstResponder, options: []) { [weak self] _, _ in
            if Thread.isMainThread { self?.publishFocusedField() } else { DispatchQueue.main.async { self?.publishFocusedField() } }
        }
        publishFocusedField()
    }

    var respondingInputElement: Element? {
        guard let first = window?.firstResponder else { return nil }
        if let field = (first as? LoomKeyFieldResponder)?.field, field.view === self, let e = field.owner { return e }
        let firstView = first as? NSView
        for (id, n) in natives {
            guard let input = n as? LoomNativeTextInput, let e = renderer.controls[id], e.kind == .textField || e.kind.isFieldInput else { continue }
            if input.responder === first || firstView?.isDescendant(of: input.view) == true { return e }
        }
        for (id, field) in fields where field === first || field.currentEditor() === first {
            if let e = renderer.controls[id] { return e }
        }
        return nil
    }
}

extension LoomView: DocumentEventHost {
    public var documentEventTime: Double { CACurrentMediaTime() }

    func removeWindowInputMonitor() {
        if let monitor = windowInputMonitor { NSEvent.removeMonitor(monitor) }
        windowInputMonitor = nil
    }

    func updateWindowInputMonitor() {
        let needed = LoomDocumentEventBindingPolicy.needsWindowInputMonitor(
            hasWindow: window != nil, isAppTrust: runtime.trust == .app,
            hasHandler: runtime.hasHandler(Self.windowInputHandler)
        )
        switch LoomDocumentEventBindingPolicy.monitorTransition(needed: needed, installed: windowInputMonitor != nil) {
        case .keep: return
        case .remove: removeWindowInputMonitor()
        case .install:
            windowInputMonitor = NSEvent.addLocalMonitorForEvents(matching: [.scrollWheel, .leftMouseDown, .rightMouseDown]) { [weak self] event in
                guard let self, let window = self.window, event.window === window, self.runtime.trust == .app else { return event }
                self.reportWindowInput(event, in: window)
                return event
            }
        }
    }

    func reportWindowInput(_ event: NSEvent, in window: NSWindow) {
        let input: DocumentWindowInput
        switch event.type {
        case .scrollWheel:
            input = LoomDocumentEventBindingPolicy.windowInput(
                eventKind: .scroll, dx: Double(event.scrollingDeltaX), dy: Double(event.scrollingDeltaY),
                phase: LoomEventPhase(event.phase), precise: event.hasPreciseScrollingDeltas,
                momentum: !event.momentumPhase.isEmpty
            )
        case .leftMouseDown:
            input = LoomDocumentEventBindingPolicy.windowInput(eventKind: .primaryDown, control: event.modifierFlags.contains(.control))
        default:
            input = LoomDocumentEventBindingPolicy.windowInput(eventKind: .secondaryDown)
        }
        reportWindowInput(input, over: windowInputIsOver(event, in: window))
    }

    private func windowInputIsOver(_ event: NSEvent, in window: NSWindow) -> Bool {
        guard bounds.contains(convert(event.locationInWindow, from: nil)), let content = window.contentView,
              let hit = content.hitTest(content.convert(event.locationInWindow, from: nil)) else { return false }
        return hit.isDescendant(of: self)
    }
}

extension LoomView: LoomGestureHost {
    public var pointerGestureActive: Bool { gestures.isActive }
    package var heldModifiers: LoomModifierFlags { LoomView.input.modifiers }
    package var isInWindow: Bool { window != nil }
    package var tracksPointer: Bool {
        get { renderer.tracking }
        set { renderer.tracking = newValue }
    }

    public func beginDragGesture(at p: CGPoint) {
        gestureMouseDown(p)
    }

    package func dragDidEnd() {
        if LoomDocumentEventBindingPolicy.shouldSettleOffscreenRows(isLiveResizing: isLiveResizing) { settleOffscreenRows() }
    }

    package func monitorPinches(_ handle: @escaping (LoomPinchEvent) -> Bool) -> LoomEventMonitor {
        LoomView.input.monitor([.magnify, .rotate]) { [weak self] event in
            guard let self, let window = self.window, event.eventWindow === window else { return false }
            let kind = LoomDocumentEventBindingPolicy.gestureKind(for: event.eventKind)
            return handle(LoomPinchEvent(kind: kind == .magnify ? .magnify : .rotate, location: self.convert(event.locationInWindow, from: nil),
                                         phase: event.eventPhase, amount: LoomDocumentEventBindingPolicy.gestureAmount(
                                            for: kind, magnification: event.magnification, rotation: event.rotation)))
        }
    }

    func gestureMagnify(_ event: LoomInputEvent, at p: CGPoint) -> Bool {
        gestureMagnify(at: p, phase: event.eventPhase, magnification: event.magnification)
    }

    func gestureRotate(_ event: LoomInputEvent, at p: CGPoint) -> Bool {
        gestureRotate(at: p, phase: event.eventPhase, degrees: CGFloat(event.rotation))
    }

    func gestureScroll(_ event: LoomInputEvent, at p: CGPoint) -> Bool {
        gestureScroll(at: p, phase: event.eventPhase, momentum: event.eventMomentum, dx: event.scrollingDeltaX, dy: event.scrollingDeltaY,
                      timestamp: event.timestamp, precise: event.hasPreciseScrollingDeltas, modifiers: event.eventModifiers, inverted: event.isDirectionInvertedFromDevice)
    }
}

extension LoomView: LoomOpeningPressSource {
    var openingPressWindow: LoomHostWindow? { window }
    var openingPressInput: LoomInputHost { LoomView.input }
}

public extension LoomView {
    static func protectOpeningPress(in window: LoomHostWindow?) {
        LoomOpeningPress.current(in: window)?.protect()
    }

    func routeCapturedPointer(_ event: NSEvent) -> Bool { routeCapturedPointer(event as LoomInputEvent) }
    func capturesGesture(_ event: NSEvent) -> Bool { capturesGesture(event as LoomInputEvent) }
    func deliverCapturedGesture(_ event: NSEvent) { deliverCapturedGesture(event as LoomInputEvent) }
}

@MainActor
final class LoomAllowFilter {
    private var rule = LoomAllowRule()
    private var restoring = false

    var pattern: String {
        get { rule.pattern }
        set { rule.pattern = newValue }
    }

    func willChange(_ textView: NSTextView, _ affectedCharRange: NSRange, _ replacementString: String?) {
        guard !restoring, replacementString != nil, !pattern.isEmpty else { return }
        rule.willChange(textView.string, in: affectedCharRange, marked: textView.hasMarkedText() ? textView.markedRange() : nil)
    }

    func didChange(_ notification: Notification) -> Bool {
        guard !restoring else { return false }
        guard let editor = notification.object as? NSTextView else { return true }
        switch rule.didChange(editor.string, isComposing: editor.hasMarkedText()) {
        case .keep: return true
        case .wait: return false
        case let .restore(text, inserted, selection):
            restoring = true
            defer { restoring = false }
            editor.insertText(text, replacementRange: inserted)
            editor.setSelectedRange(selection)
            return false
        }
    }

    func finishComposition(_ editor: NSText) -> Bool {
        guard let editor = editor as? NSTextView else { return false }
        if editor.hasMarkedText() {
            willChange(editor, editor.markedRange(), "")
            guard rule.isPending else { return false }
            editor.unmarkText()
            editor.inputContext?.discardMarkedText()
        }
        return rule.isPending && didChange(Notification(name: NSText.didChangeNotification, object: editor))
    }
}

private extension NSTextField {
    func joinsLines(_ textView: NSTextView, _ range: NSRange, _ replacement: String?) -> Bool {
        guard cell?.usesSingleLineMode == true, let line = replacement.flatMap(LoomSingleLine.joined) else { return false }
        textView.insertText(line, replacementRange: range)
        return true
    }
}

final class LoomTextInputField: NSTextField, NSTextViewDelegate {
    let filter = LoomAllowFilter()

    func textView(_ textView: NSTextView, shouldChangeTextIn affectedCharRange: NSRange, replacementString: String?) -> Bool {
        if joinsLines(textView, affectedCharRange, replacementString) { return false }
        filter.willChange(textView, affectedCharRange, replacementString)
        return true
    }

    override func textDidChange(_ notification: Notification) {
        if filter.didChange(notification) { super.textDidChange(notification) }
    }

    override func textShouldEndEditing(_ textObject: NSText) -> Bool {
        if filter.finishComposition(textObject) {
            super.textDidChange(Notification(name: NSText.didChangeNotification, object: textObject))
        }
        return super.textShouldEndEditing(textObject)
    }
}

final class LoomSecureTextInputField: NSSecureTextField, NSTextViewDelegate {
    let filter = LoomAllowFilter()

    func textView(_ textView: NSTextView, shouldChangeTextIn affectedCharRange: NSRange, replacementString: String?) -> Bool {
        if joinsLines(textView, affectedCharRange, replacementString) { return false }
        filter.willChange(textView, affectedCharRange, replacementString)
        return true
    }

    override func textDidChange(_ notification: Notification) {
        if filter.didChange(notification) { super.textDidChange(notification) }
    }

    override func textShouldEndEditing(_ textObject: NSText) -> Bool {
        if filter.finishComposition(textObject) {
            super.textDidChange(Notification(name: NSText.didChangeNotification, object: textObject))
        }
        return super.textShouldEndEditing(textObject)
    }
}

extension LoomMultilineField {
    static func lineHeight(_ font: LoomFont) -> CGFloat {
        NSLayoutManager().defaultLineHeight(for: font)
    }

    static func lines(_ text: String, font: LoomFont, width: CGFloat, limit: Int) -> Int {
        guard !text.isEmpty else { return 1 }
        let storage = NSTextStorage(string: text, attributes: [.font: font])
        let manager = NSLayoutManager()
        let container = NSTextContainer(size: CGSize(width: max(1, width), height: .greatestFiniteMagnitude))
        container.lineFragmentPadding = 0
        manager.addTextContainer(container)
        storage.addLayoutManager(manager)
        manager.ensureLayout(for: container)
        var used = manager.usedRect(for: container).height
        if manager.extraLineFragmentTextContainer != nil { used = max(used, manager.extraLineFragmentRect.maxY) }
        return LoomFieldLines.count(filling: used, lineHeight: lineHeight(font), limit: limit)
    }

    static func configure(_ field: NSTextField, multiline: Bool) {
        field.cell?.usesSingleLineMode = !multiline
        field.cell?.isScrollable = !multiline
        field.cell?.wraps = multiline
        field.lineBreakMode = multiline ? .byWordWrapping : .byClipping
    }

    static func insertsNewline(_ selector: Selector, modifiers: NSEvent.ModifierFlags) -> Bool {
        if selector == #selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)) || selector == #selector(NSResponder.insertLineBreak(_:)) { return true }
        return selector == #selector(NSResponder.insertNewline(_:)) && !modifiers.intersection([.shift, .option]).isEmpty
    }
}
