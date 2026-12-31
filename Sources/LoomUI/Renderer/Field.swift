import CLoomBridge
import CLoomHost
import LoomBridge
import Foundation
import LoomCore

final class FieldTexts {
    enum Key: Hashable {
        case id(String)
        case secret(String)

        var name: String { switch self { case let .id(name), let .secret(name): return name } }
    }

    private var kept: [Key: String] = [:]
    private var told: [Key: String] = [:]

    static func key(_ e: Element) -> Key? {
        let s = e.style
        if !s.secretField.isEmpty { return .secret(s.secretField) }
        return s.binding == nil && s.onChange == nil && !s.id.isEmpty ? .id(s.id) : nil
    }

    static func value(_ text: String, for e: Element) -> String { e.kind == .codeField ? LoomCodeEntry.sanitized(text, limit: Field.limit(e)) : text }

    subscript(key: Key) -> String {
        get { told[key] ?? kept[key] ?? "" }
        set { (kept[key], told[key]) = (newValue, nil) }
    }

    func hear(_ text: String, from name: String) { told[.id(name)] = text }

    func forgetHidden(in screen: Screen) {
        guard !told.isEmpty else { return }
        screen.forEachVisibleField { if Field.secret($0) { told[.id($0.style.id)] = nil } }
    }

    func text(_ e: Element) -> String { Self.key(e).flatMap { told[$0] ?? kept[$0] } ?? e.style.text }

    func drafts(in screen: Screen) -> [Value] {
        forgetHidden(in: screen)
        guard !kept.isEmpty else { return [] }
        var drafts: [Value] = []
        screen.forEachVisibleField { e in
            guard !Field.secret(e), let key = Self.key(e), let text = kept[key] else { return }
            drafts.append(.list([.string(key.name), .string(text)]))
        }
        return drafts
    }

    var holdsSecret: Bool { kept.contains { key, text in if case .secret = key { !text.isEmpty } else { false } } }

}

public final class Field {
    public weak var element: Element?
    private let texts: FieldTexts
    private let secretName: String
    var ownsInput: Bool { element?.style.secretField == secretName }
    private var contents: LoomFieldEditor
    private weak var shaped: TextBlock?
    private var stops: LoomBridgeObject?

    func caretStops(_ block: TextBlock) -> LoomBridgeObject? {
        if block !== shaped {
            shaped = block
            stops = block.isTwoWay ? try? LoomBridgeObject(loom_field_stops()) : nil
        }
        return stops
    }

    var editor: LoomFieldEditor {
        get { contents }
        _modify {
            let before = spot != nil ? (contents.edit.anchor, contents.edit.caret, contents.text) : nil
            defer {
                if let (anchor, caret, text) = before, anchor != contents.edit.anchor || caret != contents.edit.caret || !text.utf16.elementsEqual(contents.text.utf16) {
                    spot = nil
                }
            }
            yield &contents
        }
    }
    private(set) var spot: FieldSpot?
    private(set) var synced: String
    var shift = 0.0
    var scroll = 0.0
    var revealed: [CGSize] = []
    var since: Double

    init(_ element: Element, texts: FieldTexts = FieldTexts(), session: UInt32, since: Double) {
        self.element = element
        secretName = element.style.secretField
        self.texts = texts
        self.since = since
        synced = texts.text(element)
        contents = LoomFieldEditor(text: synced, multiline: LoomFieldStep.takesLines(element), limit: Self.limit(element), sessionID: UInt64(session))
        editor.edit.allow = element.style.allow
    }

    static let kinds: Set<NodeKind> = [.textField, .searchField, .tokenField, .codeField, .keyEntry]
    static func takes(_ e: Element) -> Bool { kinds.contains(e.kind) }
    static func takesKeys(_ e: Element) -> Bool { e.kind == .keyEntry || e.kind == .codeField }
    static func opens(_ e: Element) -> Bool { !e.style.disabled || takesKeys(e) }
    static func secret(_ e: Element) -> Bool { e.style.secure || !e.style.secretField.isEmpty }
    static func limit(_ e: Element) -> Int { e.kind == .codeField ? max(1, e.style.columns) : max(0, e.style.limit) }
    static func multiline(_ e: Element) -> Bool { e.kind == .textField && e.style.lineLimit > 1 }
    static func wraps(_ e: Element, empty: Bool) -> Bool { multiline(e) || empty && wrapsPlaceholder(e) }
    static func wrapsPlaceholder(_ e: Element) -> Bool { e.kind == .textField && e.style.placeholderLines != 1 && !e.style.placeholder.isEmpty }
    static let margin = 5.0
    static func sides(_ e: Element, _ type: Typesetter) -> (leading: CGFloat, trailing: CGFloat) {
        let hosted = e.kind == .textField && type.hostsTextFields
        let edge = e.kind == .textField && !multiline(e) ? type.textFieldInset + 2 : 10
        return (max(hosted ? 0 : edge, e.style.logicalPadding.leading), hosted ? 8 : edge)
    }

    static func ink(_ e: Element, _ palette: Palette) -> Ink {
        palette.ink(e.effectiveForeground, "text").faded(e.kind == .textField && e.style.disabled ? 0.5 : 1)
    }

    static func prefix(_ e: Element) -> String { affix(e, e.style.prefix) }
    static func suffix(_ e: Element) -> String { affix(e, e.style.suffix) }

    private static func affix(_ e: Element, _ text: String) -> String {
        guard e.kind == .textField, !e.style.secure else { return "" }
        return multiline(e) ? text : LoomSingleLine.flattened(text)
    }

    static func block(_ e: Element, _ type: Typesetter, width: CGFloat, text: String? = nil) -> TextBlock {
        let s = e.style
        var shown = text ?? s.text
        if s.secure { shown = String(repeating: "•", count: shown.count) }
        shown = prefix(e) + shown
        let suffix = shown.isEmpty ? "" : suffix(e), hint = type.palette.ink(s.tint, "secondary")
        let ink = shown.isEmpty ? hint : ink(e, type.palette)
        let label = shown.isEmpty ? TokenList.hint(e) : shown, face = TokenList.face(e, type.palette)
        let wraps = wraps(e, empty: shown.isEmpty)
        let limit = !wraps ? 1 : !shown.isEmpty ? 0 : wrapsPlaceholder(e) ? s.placeholderLines : s.lineLimit
        var spans = [Span(text: label.isEmpty ? "\u{200b}" : label, face: face, ink: ink, kern: s.secure && !shown.isEmpty ? SecretDots(face).kern : 0)]
        if !suffix.isEmpty { spans.append(Span(text: suffix, face: face, ink: hint)) }
        return type.block(Typesetter.Key(spans: spans, width: wraps ? Double(max(1, width)) : .infinity, limit: limit, truncation: wraps ? .end : .clip,
                                         editing: multiline(e) && !shown.isEmpty, inField: e.kind == .textField))
    }

    var edit: LoomTextEdit {
        get { editor.edit }
        _modify { yield &editor.edit }
    }

    private var hidesWords: Bool { element?.style.secure == true }

    func unit(_ clicks: Int, at offset: Int) -> Range<Int> {
        if hidesWords { return 0..<edit.length }
        guard clicks > 2 else { return edit.dictionaryWord(at: offset) }
        guard edit.multiline else { return 0..<edit.length }
        let range = (edit.text as NSString).paragraphRange(for: NSRange(location: min(offset, edit.length), length: 0))
        return range.location..<NSMaxRange(range)
    }

    func word(from offset: Int, forward: Bool, deleting: Bool) -> Int {
        if hidesWords { return forward ? edit.length : 0 }
        let edge = edit.dictionaryWord(from: offset, forward: forward)
        guard deleting, edit.multiline, LoomSystem.current != .mac, edge != offset else { return edge }
        return LoomFieldCaret.wordDeletionEdge(in: edit.text as NSString, from: offset, to: edge)
    }

    func place(_ spot: FieldSpot, extending: Bool = false) {
        edit.place(spot.offset, extending: extending)
        self.spot = edit.caret == spot.offset ? spot : nil
    }

    func whole(_ spot: FieldSpot) -> FieldSpot { FieldSpot(offset: edit.character(at: spot.offset), line: spot.line, isAtGlyph: spot.isAtGlyph) }

    public var session: UInt32 { UInt32(truncatingIfNeeded: editor.sessionID) }

    func sync() -> Bool {
        guard let element else { return false }
        edit.limit = Self.limit(element)
        edit.multiline = LoomFieldStep.takesLines(element)
        edit.allow = element.style.allow
        guard FieldTexts.key(element) != nil || element.style.binding != nil && edit.marked == nil else { return false }
        return sync(text: texts.text(element))
    }

    private func matchesSyncedText(_ text: String) -> Bool {
        element.flatMap(FieldTexts.key) == nil ? text == synced : text.utf16.elementsEqual(synced.utf16)
    }

    func sync(text: String) -> Bool {
        guard !matchesSyncedText(text) else { return false }
        synced = text
        let caret = LoomFieldCaret.location(after: text, replacing: edit.text, caret: edit.selection)
        let changed = editor.event(.resetText, synced).anyChange
        if changed { edit.place(caret) }
        return changed
    }

    func unsaved() -> String? {
        guard edit.marked == nil || edit.allow.isEmpty && (edit.limit <= 0 || edit.text.count <= edit.limit) else { return nil }
        let text = element?.kind == .searchField ? edit.text.trimmingCharacters(in: .whitespacesAndNewlines) : edit.text
        guard !matchesSyncedText(text) else { return nil }
        synced = text
        return synced
    }
}

struct SecretDots {
    let kern: Double

    init(_ face: Face) {
        let boldness = (face.weight - 400) / 300
        kern = face.size * (0.159 + 0.03 * boldness)
    }
}

struct FieldSpot {
    var offset: Int
    var line: Int
    var column: Double?
    var isAtGlyph = false
}

private extension LoomFieldHit {
    var place: FieldSpot { FieldSpot(offset: offset, line: line, column: column.isFinite ? column : nil, isAtGlyph: atGlyph) }
}

struct FieldLayout {
    let block: TextBlock
    let area: CGRect
    let clip: CGRect
    let textWidth: Double
    let left: Double
    let hang: Double
    let top: Double
    let align: Align
    let overflow: Double
    private let spot: FieldSpot?
    let edit: LoomTextEdit
    private let secure: Bool
    private let multiline: Bool
    private let wraps: Bool
    private let mirrored: Bool
    let prefix: Int
    private let stops: LoomBridgeObject?
    private let opening: String
    private let hasSuffix: Bool
    let showsHint: Bool

    init(_ e: Element, _ type: Typesetter, field: Field?, texts: FieldTexts) {
        let sides = Field.sides(e, type)
        multiline = Field.multiline(e)
        edit = field?.edit ?? LoomTextEdit(texts.text(e))
        opening = Field.prefix(e)
        prefix = opening.utf8.count
        hasSuffix = !Field.suffix(e).isEmpty
        showsHint = edit.text.isEmpty && prefix == 0
        let wrapped = Field.wraps(e, empty: showsHint)
        let plain = CGRect(x: e.rightToLeft ? sides.trailing : sides.leading, y: 0, width: max(0, e.frame.width - sides.leading - sides.trailing), height: e.frame.height)
        let isSearch = e.kind == .searchField || e.kind == .textField && type.alignsTextFieldsByWritingDirection
        mirrored = !multiline && (isSearch && !showsHint ? edit.marked?.lowerBound != 0 && LoomTextDirection.startsRightToLeft(edit.committedText)
            : e.rightToLeft && (e.kind == .searchField || e.kind == .tokenField || e.style.textAlign == .end))
        block = Field.block(e, type, width: plain.width, text: edit.text)
        stops = field?.caretStops(block)
        area = e.kind == .tokenField ? type.tokens(e).area(e) : plain
        overflow = multiline ? max(0, Double(block.size.height - area.height) + Field.margin * 2) : 0
        let rounding = e.kind == .textField ? type.fieldLine(block.layout.face).rounding : 0
        top = multiline ? Field.margin - min(overflow, field?.scroll ?? 0) : Double(area.minY) + Double(area.height - block.size.height - rounding) / 2
        clip = multiline ? area.insetBy(dx: 0, dy: min(CGFloat(Field.margin), area.height / 2)) : area
        spot = field?.spot
        let end = multiline ? 0 : block.x(0, block.end(0))
        hang = showsHint ? 0 : max(0, -end)
        textWidth = max(Double(block.size.width), end) + hang
        left = Double(area.minX) + (mirrored ? max(0, Double(area.width) - textWidth - 1) : 0) - (field?.shift ?? 0)
        align = multiline ? e.style.textAlign : .start
        secure = e.style.secure
        wraps = wrapped
    }

    var sizes: [CGSize] { [area.size, CGSize(width: textWidth, height: Double(block.size.height))] }

    func lead(_ line: Int) -> Double { left + hang + block.lead(line, width: Double(area.width), align: align) }

    private enum Query: UInt32 { case spot = 1, beside, edge, vertical, character, caret, reveal, direction, selection, pull, holds, measured }

    private func probe(_ query: Query, _ offset: Int = 0, step: Int = 0, point: CGPoint = .zero, at place: FieldSpot? = nil, field: Field? = nil) -> LoomFieldHit {
        let focus = place ?? spot
        let shape = LoomFieldShape(x: loom_text_x, byte: loom_text_byte, glyph: { block, line, byte in
            let g = loom_text_glyph(block, line, byte)
            return LoomFieldGlyph(byte: g.start, left: g.left, right: g.right, count: g.glyphs, rtl: g.backwards)
        }, extents: loom_text_extents, edge: loom_text_extent_edge, block: block.id, mixed: block.isTwoWay, secure: secure, wraps: wraps,
           hint: showsHint, trailing: mirrored || align == .end, suffix: hasSuffix, multiline: multiline,
           scroll: field?.scroll ?? 0, shift: field?.shift ?? 0, overflow: overflow, textWidth: textWidth, left: left, hang: hang, top: top, ascent: block.ascent,
           descent: block.descent, areaX: area.minX, areaY: area.minY, width: area.width, height: area.height,
           held: focus?.offset ?? -1, row: focus?.line ?? 0, atGlyph: focus?.isAtGlyph ?? false)
        let head = Array(opening.utf8)
        let rows = (0..<block.lines).map { i in
            LoomFieldHitLine(start: block.start(i), end: block.end(i), lead: block.lead(i, width: Double(area.width), align: align),
                          baseline: block.baselines[i], width: block.widths[i], rtl: block.isRightToLeft(i))
        }
        defer { withExtendedLifetime(stops) {} }
        return edit.withEditor { id, text in
            loom_field_hit(id, stops?.id ?? 0, shape, rows, rows.count, text, text.count, head, head.count, query.rawValue, max(0, offset), Int64(step), point.x, point.y)
        }
    }

    func caret(_ offset: Int, at place: FieldSpot? = nil) -> CGRect {
        let hit = probe(.caret, offset, at: place)
        return CGRect(x: hit.x, y: hit.y, width: hit.width, height: hit.height)
    }

    @discardableResult
    func scroll(_ field: Field, by distance: CGPoint? = nil) -> Bool {
        let hit = probe(distance == nil ? .reveal : .pull, point: distance ?? .zero, field: field)
        if hit.available { (field.scroll, field.shift) = (hit.x, hit.y) }
        return hit.available
    }

    var measuredLines: Int { probe(.measured).offset }

    func rects(_ range: Range<Int>) -> [CGRect] {
        guard !range.isEmpty, !edit.text.isEmpty, let bytes = try? probe(.selection, range.lowerBound, step: range.upperBound).parts.bytes() else { return [] }
        var reader = LoomRustReader(bytes), frames: [CGRect] = []
        while let rect = reader.rect() { frames.append(rect) }
        return frames
    }

    func spot(_ p: CGPoint) -> FieldSpot { probe(.spot, point: p).place }
    func character(under p: CGPoint) -> Int { probe(.character, point: p).offset }
    func isRightToLeft(at offset: Int) -> Bool { block.isTwoWay && probe(.direction, offset).available }

    func beside(_ offset: Int, right: Bool) -> FieldSpot? {
        guard block.isTwoWay, !secure, !edit.text.isEmpty else { return nil }
        let hit = probe(.beside, offset, step: right ? 1 : 0)
        return hit.available ? hit.place : nil
    }

    func edge(_ offset: Int, end: Bool) -> FieldSpot { probe(.edge, offset, step: end ? 1 : 0).place }

    func step(_ offset: Int, lines: Int) -> FieldSpot {
        let column = spot.flatMap { $0.offset == offset ? $0.column : nil }
        return probe(.vertical, offset, step: lines, point: CGPoint(x: column ?? .nan, y: 0)).place
    }

    var page: Int { LoomTextEdit.linesPerPage(height: Double(area.height) - Field.margin * 2, lineHeight: block.height) }
}

extension Screen {
    public var alignsTextFieldsByWritingDirection: Bool {
        get { type.alignsTextFieldsByWritingDirection }
        set { type.alignsTextFieldsByWritingDirection = newValue }
    }

    public var hostsTextFields: Bool {
        get { type.hostsTextFields }
        set { type.hostsTextFields = newValue }
    }
}
