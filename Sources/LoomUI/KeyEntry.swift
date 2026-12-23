import AppKit
import LoomCore

extension LoomView {
    public var focusesKeyEntry: Bool {
        guard let responder = window?.firstResponder as? LoomKeyFieldResponder else { return false }
        return responder.field is KeyEntryLayer && responder.view === self
    }

    func keyEntry(at p: CGPoint) -> KeyEntryLayer? {
        guard renderer.keyEntriesCount > 0, let e = hit(runtime.root, p, { $0.kind == .keyEntry })?.0 else { return nil }
        return e.renderObject as? KeyEntryLayer
    }

    func keyEntryMouseDown(_ event: NSEvent, _ p: CGPoint) -> Bool {
        guard let entry = keyEntry(at: p) else { return false }
        entry.view = self
        let wasFocused = entry.isFocused
        if !wasFocused, window?.makeFirstResponder(entry.responder) != true { return true }
        keyEntryTracking = entry
        entry.pointer("click", event, at: entry.convert(p, from: content), wasFocused: wasFocused)
        return true
    }

    func keyEntryMouseDragged(_ event: NSEvent) -> Bool {
        guard let entry = keyEntryTracking else { return false }
        if entry.isFocused { entry.pointer("drag", event, at: entry.convert(convert(event.locationInWindow, from: nil), from: content), wasFocused: true) }
        return true
    }

    func keyEntryMouseUp() -> Bool {
        guard keyEntryTracking != nil else { return false }
        keyEntryTracking = nil
        return true
    }

    func keyEntryCursor(at p: CGPoint) -> NSCursor? {
        keyEntry(at: p) != nil ? .iBeam : nil
    }

    func keyFieldSubmitted(_ e: Element, _ text: String) {
        if !e.style.secretField.isEmpty {
            performSecretSubmit(e, text)
            return
        }
        guard let a = e.style.onTap else { return }
        runtime.perform(action: a, on: e, arguments: [.string(text)])
    }

    func moveFocus(from entry: LoomLayer, forward: Bool) {
        if let element = focusables().first(where: { $0.renderObject === entry }) {
            focused = element
        }
        moveFocus(forward: forward)
    }
}

final class LoomKeyEntryResponder: LoomKeyFieldResponder {
    private var entry: KeyEntryLayer? { field as? KeyEntryLayer }

    override func insertText(_ insertString: Any) {
        entry?.insert(insertString)
    }

    override func doCommand(by selector: Selector) {
        if entry?.perform(selector) == false { nextResponder?.doCommand(by: selector) }
    }

    override func selectAll(_ sender: Any?) {
        entry?.selectAll()
    }

    @objc func copy(_ sender: Any?) {
        entry?.copySelection()
    }

    @objc func cut(_ sender: Any?) {
        entry?.cutSelection()
    }

    @objc func paste(_ sender: Any?) {
        entry?.pasteText()
    }

    @objc func validateMenuItem(_ item: NSMenuItem) -> Bool {
        entry?.validate(item.action) ?? false
    }
}

final class KeyEntryLayer: LoomLayer, LoomKeyFieldLayer {
    weak var view: LoomView?
    let responder = LoomKeyEntryResponder()
    private(set) lazy var accessibilityEntry = LoomKeyEntryAccessibility(entry: self)

    private var entry = LoomKeyEntry()
    private(set) var label = ""
    private(set) var spoken = ""
    private(set) var locked = false

    override init() {
        super.init()
        responder.field = self
    }

    override init(layer: Any) { super.init(layer: layer) }

    required init?(coder: NSCoder) { fatalError() }

    var acceptsFocus: Bool { true }
    var isFocused: Bool { view?.window?.firstResponder === responder }
    var text: String { entry.text }
    var selection: Range<Int> { entry.selection }
    var selectedText: String { entry.selected }

    func reset() {
        if isFocused { view?.window?.makeFirstResponder(nil) }
        if view?.keyEntryTracking === self { view?.keyEntryTracking = nil }
        entry = LoomKeyEntry()
        label = ""
        spoken = ""
        locked = false
    }

    override func configure(_ e: Element, theme: LoomTheme) {
        let style = e.style
        let next = LoomKeyEntry(text: style.text, markers: style.markers)
        let textChanged = next.text != text
        let selectionChanged = next.selection != selection
        entry = next
        label = style.accessibilityLabel
        spoken = style.accessibilityValue.asString ?? ""
        locked = style.disabled
        guard isFocused else { return }
        if textChanged { NSAccessibility.post(element: accessibilityEntry, notification: .valueChanged) }
        if textChanged || selectionChanged { NSAccessibility.post(element: accessibilityEntry, notification: .selectedTextChanged) }
    }

    private func send(_ record: Value) {
        guard let view, let e = owner else { return }
        view.nativeChanged(e, record)
    }

    func submit() {
        guard let view, let e = owner else { return }
        view.keyFieldSubmitted(e, text)
    }

    func becameFocused() -> Bool {
        send(LoomKeyEntry.focus(true))
        return true
    }

    func resignedFocus() {
        send(LoomKeyEntry.focus(false))
    }

    func pointer(_ kind: String, _ event: NSEvent, at point: CGPoint, wasFocused: Bool) {
        guard !locked else { return }
        send(LoomKeyEntry.pointer(kind, at: point, clicks: event.clickCount, shift: event.modifierFlags.contains(.shift), wasFocused: wasFocused))
    }

    func keyDown(_ event: NSEvent) -> Bool {
        if event.keyCode == 48 {
            moveFocus(forward: !event.modifierFlags.contains(.shift))
            return true
        }
        guard !locked, !isBusy else { return true }
        if event.keyCode == 115 || event.keyCode == 119 {
            send(LoomKeyEntry.command(event.keyCode == 115 ? "home" : "end", shift: event.modifierFlags.contains(.shift)))
            return true
        }
        responder.interpretKeyEvents([event])
        return true
    }

    func insert(_ insertString: Any) {
        let string = (insertString as? NSAttributedString)?.string ?? (insertString as? String) ?? ""
        guard !string.isEmpty, !locked else { return }
        send(LoomKeyEntry.text("insert", string))
    }

    func perform(_ selector: Selector) -> Bool {
        switch LoomKeyEntry.action(for: NSStringFromSelector(selector)) {
        case .submit: submit()
        case let .moveFocus(forward): moveFocus(forward: forward)
        case .selectAll: selectAll()
        case .pass: return false
        case let .command(name, shift): if !locked { send(LoomKeyEntry.command(name, shift: shift)) }
        case .ignore: break
        }
        return true
    }

    private func moveFocus(forward: Bool) {
        view?.moveFocus(from: self, forward: forward)
    }

    func selectAll() {
        guard !locked else { return }
        send(LoomKeyEntry.command("selectAll"))
    }

    func copySelection() {
        let selected = selectedText
        guard !selected.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(selected, forType: .string)
    }

    func cutSelection() {
        guard !locked, !isBusy, !selectedText.isEmpty else { return }
        copySelection()
        send(LoomKeyEntry.command("cut"))
    }

    func pasteText() {
        guard !locked, !isBusy, let string = NSPasteboard.general.string(forType: .string) else { return }
        send(LoomKeyEntry.text("paste", string))
    }

    func validate(_ action: Selector?) -> Bool {
        switch action {
        case #selector(LoomKeyEntryResponder.copy(_:)): return !selectedText.isEmpty
        case #selector(LoomKeyEntryResponder.cut(_:)): return !locked && !selectedText.isEmpty
        case #selector(LoomKeyEntryResponder.paste(_:)): return !locked && NSPasteboard.general.string(forType: .string) != nil
        case #selector(NSResponder.selectAll(_:)): return !locked && !text.isEmpty
        default: return true
        }
    }

    func setText(_ string: String) {
        guard !locked else { return }
        send(LoomKeyEntry.text("set", string))
    }

    func select(_ range: NSRange) {
        guard !locked else { return }
        send(LoomKeyEntry.select(entry.characterRange(range)))
    }

    var screenFrame: CGRect {
        view?.screenRect(bounds, in: self) ?? .zero
    }

    var selectedRange: NSRange { entry.utf16Range(selection) }
}

final class LoomKeyEntryAccessibility: NSAccessibilityElement {
    weak var entry: KeyEntryLayer?

    init(entry: KeyEntryLayer) {
        self.entry = entry
        super.init()
    }

    private var text: String { entry?.text ?? "" }
    private var locked: Bool { entry?.locked ?? true }

    override func accessibilityParent() -> Any? { entry?.view }
    override func accessibilityFrame() -> NSRect { entry?.screenFrame ?? .zero }
    override func isAccessibilityElement() -> Bool { true }
    override func accessibilityRole() -> NSAccessibility.Role? { .textField }
    override func accessibilityLabel() -> String? {
        guard let label = entry?.label, !label.isEmpty else { return nil }
        return label
    }
    override func accessibilityValue() -> Any? { text }
    override func accessibilityValueDescription() -> String? {
        guard let spoken = entry?.spoken, !spoken.isEmpty else { return nil }
        return spoken
    }
    override func isAccessibilityEnabled() -> Bool { !locked }
    override func isAccessibilityFocused() -> Bool { entry?.isFocused ?? false }
    override func accessibilityNumberOfCharacters() -> Int { text.utf16.count }
    override func accessibilityInsertionPointLineNumber() -> Int { 0 }
    override func accessibilitySelectedTextRange() -> NSRange { entry?.selectedRange ?? NSRange(location: 0, length: 0) }
    override func accessibilitySelectedText() -> String? { entry?.selectedText }
    override func accessibilityVisibleCharacterRange() -> NSRange { NSRange(location: 0, length: text.utf16.count) }
    override func accessibilityString(for range: NSRange) -> String? { (text as NSString).substring(with: NSIntersectionRange(range, NSRange(location: 0, length: text.utf16.count))) }
    override func accessibilityLine(for index: Int) -> Int { 0 }
    override func accessibilityRange(forLine line: Int) -> NSRange { NSRange(location: 0, length: text.utf16.count) }

    override func isAccessibilitySelectorAllowed(_ selector: Selector) -> Bool {
        if selector == #selector(setAccessibilityValue(_:)) || selector == #selector(setAccessibilitySelectedTextRange(_:)) { return !locked }
        return super.isAccessibilitySelectorAllowed(selector)
    }

    override func setAccessibilityFocused(_ focused: Bool) {
        guard focused, let entry, !entry.isFocused, entry.responder.acceptsFirstResponder else { return }
        entry.view?.window?.makeFirstResponder(entry.responder)
    }

    override func setAccessibilityValue(_ value: Any?) {
        guard let entry, !entry.isBusy else { return }
        let string = (value as? String) ?? (value as? NSAttributedString)?.string ?? ""
        entry.setText(string)
    }

    override func setAccessibilitySelectedTextRange(_ range: NSRange) {
        guard let entry, !entry.isBusy else { return }
        entry.select(range)
    }

    override func accessibilityPerformConfirm() -> Bool {
        guard let entry, !entry.locked, !entry.isBusy else { return false }
        entry.submit()
        return true
    }
}
