import Foundation
import LoomCore

struct LoomTextActionHit {
    weak var element: Element?
    let index: Int
    let action: LoomHostTextAction
    let rect: CGRect

    func same(as other: LoomTextActionHit?) -> Bool {
        guard let other, let element, other.element === element else { return false }
        return other.index == index && other.action.id == action.id
    }
}

extension TextBox {
    func actionRects(_ index: Int) -> [CGRect] {
        guard actions.indices.contains(index) else { return [] }
        switch actions[index].area {
        case let .rect(rect): return [rect]
        case let .range(range): return rects(for: [range])
        }
    }

    func actionHit(at point: CGPoint) -> (index: Int, rect: CGRect)? {
        for (i, action) in actions.enumerated() {
            if case let .rect(rect) = action.area, rect.contains(point) { return (i, rect) }
        }
        for (i, action) in actions.enumerated() {
            guard case .range = action.area else { continue }
            if let rect = actionRects(i).first(where: { $0.contains(point) }) { return (i, rect) }
        }
        return nil
    }
}

extension LoomView {
    func textActionHandler(_ e: Element) -> (Element, Int32)? {
        var p: Element? = e
        while let x = p {
            if let a = x.style.onTextAction { return (x, a) }
            p = x.parent
        }
        return nil
    }

    func textActionHit(at p: CGPoint) -> LoomTextActionHit? {
        guard pointerCensus.contains(.textActions),
              let (e, _) = hitTextInteraction(at: p, matching: { $0.kind == .text && !$0.style.disabled && ($0.textLayout as? TextBox)?.actions.isEmpty == false }),
              let box = textBox(e), textActionHandler(e) != nil else { return nil }
        guard let (index, rect) = box.actionHit(at: textPoint(e, box, root: p)) else { return nil }
        return LoomTextActionHit(element: e, index: index, action: box.actions[index], rect: elementRect(rect, box: box, in: e))
    }

    func textActionRect(_ e: Element, index: Int) -> CGRect? {
        guard let box = textBox(e) else { return nil }
        let rects = box.actionRects(index)
        guard !rects.isEmpty else { return nil }
        return elementRect(rects.reduce(CGRect.null) { $0.union($1) }, box: box, in: e)
    }

    private func elementRect(_ rect: CGRect, box: TextBox, in e: Element) -> CGRect {
        let origin = TextLayer.origin(box, bounds: CGRect(origin: .zero, size: e.frame.size), inset: e.style.padding, align: e.style.textAlign)
        return rect.offsetBy(dx: origin.x, dy: origin.y)
    }

    @discardableResult
    func performTextAction(_ phase: String, _ hit: LoomTextActionHit) -> Bool {
        guard let e = hit.element, let (owner, action) = textActionHandler(e) else { return false }
        let r = hit.rect
        runtime.perform(action: action, on: owner, arguments: [
            .string(phase), .string(hit.action.id), hit.action.payload,
            .double(Double(r.minX)), .double(Double(r.minY)), .double(Double(r.width)), .double(Double(r.height))
        ])
        return true
    }

    func updateTextActionHover(_ p: CGPoint?) {
        let now = p.flatMap { textActionHit(at: $0) }
        if let old = hoveredTextAction, old.same(as: now) { return }
        let old = hoveredTextAction
        hoveredTextAction = now
        if let old { performTextAction("exit", old) }
        if let now { performTextAction("enter", now) }
    }

    func textActionAccessibilityChildren(of e: Element, parent: LoomAccessibilityElement) -> [Any] {
        guard let box = textBox(e), !box.actions.isEmpty, textActionHandler(e) != nil else { return [] }
        return box.actions.indices.compactMap { index in
            let action = box.actions[index]
            let text: String
            switch action.area {
            case let .range(range): text = box.string.substring(with: range)
            case .rect: text = ""
            }
            let label = action.label ?? text
            guard !label.isEmpty else { return nil }
            let ax = LoomAccessibilityElement()
            ax.view = self
            ax.element = e
            ax.textAction = (index, action.id, label)
            ax.hostLink = box.key.host
            ax.setAccessibilityParent(parent)
            return ax
        }
    }

    func performAccessibilityTextAction(_ phase: String, element e: Element, index: Int, id: String) -> Bool {
        guard !e.style.disabled, !isBusy(e), let box = textBox(e), box.actions.indices.contains(index), box.actions[index].id == id,
              let rect = textActionRect(e, index: index) else { return false }
        return performTextAction(phase, LoomTextActionHit(element: e, index: index, action: box.actions[index], rect: rect))
    }
}
