import Foundation
import LoomCore

public struct LoomMarkdownLink: Hashable {
    public let target: String
}

public typealias LoomTextMenuPresenter = (LoomView, LoomTextMenu) -> Void
public typealias LoomTextCopier = (String) -> Bool
public typealias LoomAttributedTextCopier = (NSAttributedString) -> Bool

extension LoomView {
    func textMenuKind(_ e: Element) -> LoomTextMenuKind? {
        guard e.kind == .text, !e.style.hidden else { return nil }
        if e.style.onLink != nil { return .anywhere }
        if TextSystem.hasMarkup(e), let box = e.textLayout as? TextBox, !box.links.isEmpty || box.quotes.contains(where: { $0.link != nil }) {
            var p = e.parent
            while let x = p {
                if x.style.onLink != nil { return .anywhere }
                p = x.parent
            }
        }
        return e.style.selectable ? .linksOrSelection : nil
    }

    func contextMenuElement(at point: CGPoint) -> Element? {
        guard let found = hitTextInteraction(at: point, matching: { self.opensMenu($0) || (self.textMenu != nil && self.textMenuKind($0) != nil) },
                                             whenOccluded: opensMenu)?.0 else { return nil }
        if opensMenu(found), found.style.yieldsToControls, controlAbove(found, at: point, scrollOnly: false) { return nil }
        return found
    }

    func preservesResponderForSelectionOnlyMenu(at point: CGPoint, passiveOnly: Bool = false) -> Bool {
        guard let selectionOnlyTextMenu, let element = contextMenuElement(at: point), element.style.onMenu == nil else { return false }
        if passiveOnly {
            guard element.kind == .text, !element.style.selectable, !element.style.disabled,
                  hit(runtime.root, point, { $0 === element || isInteractive($0) })?.0 === element else { return false }
        }
        return selectionOnlyTextMenu(element)
    }

    func textMenuContent(_ e: Element, at p: CGPoint) -> (selection: LoomTextMenuSelection, link: String?, linkValue: Any?, attributed: NSAttributedString?, selectionOnly: Bool, spans: LoomRichText?)? {
        guard textSelectionPermitted, let kind = textMenuKind(e), let box = textBox(e) else { return nil }
        let local = textPoint(e, box, root: p)
        guard local.x >= 0, local.y >= 0, local.x <= box.size.width, local.y <= box.size.height else { return nil }
        let selectionOnly = selectionOnlyTextMenu?(e) == true
        let nativeSelection = usesNativeParagraphTextInteraction || selectionOnly
        if nativeSelection, e.style.disabled { return nil }
        let hit = box.linkHit(at: local)
        guard let selection = LoomTextMenuSelection(kind: kind, string: box.string, selected: textSelection.element === e ? textSelection.range : nil,
                                                    hasLink: hit != nil, linkRange: hit?.range, linkHeader: hit?.header,
                                                    selectionOnly: selectionOnly, nativeSelection: nativeSelection,
                                                    word: { box.wordRange(at: local, nativeParagraph: nativeSelection) }) else { return nil }
        if e.style.selectable, let range = selection.range, textSelection.element !== e || textSelection.range != range {
            setTextSelection(e, range)
        }
        let attributed = selection.attributedRange.flatMap { attributedText(in: $0, element: e, box: box) }
        return (selection, hit?.target, hit.map { linkValue($0.target, in: e) }, attributed, selectionOnly, selection.range.flatMap(box.selectedSpans))
    }

    public func nativeParagraphWordRange(at point: CGPoint) -> NSRange? {
        guard textSelectionPermitted, usesNativeParagraphTextInteraction,
              let (element, _) = hit(runtime.root, point, { $0.kind == .text && !$0.style.disabled }),
              let box = textBox(element), box.key.host != nil else { return nil }
        return box.wordRange(at: textPoint(element, box, root: point), nativeParagraph: true)
    }

    func linkValue(_ target: String, in e: Element) -> Any {
        if let value = runtime.libraries?.linkValue?(target) { return value }
        return e.style.spans == .null ? LoomMarkdownLink(target: target) : target
    }

    func attributedText(in range: NSRange, element: Element, box: TextBox) -> NSAttributedString? {
        if let source = originalTextForCopy?(element), source.string.utf16.elementsEqual((box.string as String).utf16) {
            guard range.location >= 0, range.location < source.length,
                  range.length > 0, range.length <= source.length - range.location else { return nil }
            return source.attributedSubstring(from: range)
        }
        if let source = nativeParagraphText, box.key.host != nil, box.string.isEqual(to: source.string) {
            guard range.location >= 0, range.location < source.length,
                  range.length > 0, range.length <= source.length - range.location else { return nil }
            return source.bridged.attributedSubstring(from: range)
        }
        return resolvingLinks(box.attributed(range), in: element)
    }

    func resolvingLinks(_ text: NSAttributedString?, in e: Element) -> NSAttributedString? {
        guard let text, runtime.libraries?.linkValue != nil || e.style.spans == .null else { return text }
        let out = NSMutableAttributedString(attributedString: text)
        text.enumerateAttribute(.link, in: NSRange(location: 0, length: text.length)) { value, range, _ in
            if let target = value as? String { out.addAttribute(.link, value: linkValue(target, in: e), range: range) }
        }
        return out
    }
}
