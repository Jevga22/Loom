import Foundation
import LoomCore

public struct PinnedRow {
    let views: [Element]
    public let dy: CGFloat

    public init?(_ loop: Element) {
        guard loop.kind == .forEach else { return nil }
        self.init(loop, loop.pinnedHeader)
    }

    init?(_ loop: Element, _ pin: (row: Element, dy: CGFloat)?) {
        guard let pin else { return nil }
        var node = loop.parent
        while let parent = node, parent.kind.isTransparent {
            if parent.kind == .forEach { return nil }
            node = parent.parent
        }
        (views, dy) = (loop.stickyViews(in: pin.row), pin.dy)
    }

    func moves(_ child: Element) -> Bool { views.contains { $0 === child } }

    static func holding(_ child: Element, in parent: Element) -> PinnedRow? {
        guard let pin = around(parent), pin.moves(child) else { return nil }
        return pin
    }

    static func around(_ parent: Element) -> PinnedRow? {
        var loop = parent
        while loop.kind != .forEach {
            guard loop.kind.isTransparent, let next = loop.parent else { return nil }
            loop = next
        }
        return PinnedRow(loop)
    }
}

extension Painter {
    func pin(around parent: Element) -> PinnedRow? { parent.mayHoldHeader ? PinnedRow.around(parent) : nil }

    func paints(_ e: Element, at p: CGPoint, in row: Element) -> Bool {
        let covered = covers(e, at: p)
        guard covered || look(e).draws else { return false }
        var node: Element? = e
        while let x = node, x !== row {
            if x.style.opacity <= 0.001 { return false }
            node = x.parent
        }
        return covered || e.kind != .text || type.placed(e).covers(p)
    }

    private func covers(_ e: Element, at p: CGPoint) -> Bool {
        let size = e.frame.size, s = e.style
        if !s.pathData.isEmpty || s.gradient != .null || s.backdrop != .null || (!s.mask.isNull && s.mask.asString?.isEmpty != true) || s.shader != .null { return true }
        if (ink(e)?.a ?? 0) > 0 { return true }
        guard palette.ink(s.borderColor, "separator").a > 0 else { return false }
        if s.borderSides.fields != nil { return Insets(borderSides: s.borderSides).borderRects(in: size).contains { $0.contains(p) } }
        return s.borderWidth > 0 && (p.x < s.borderWidth || p.y < s.borderWidth || p.x >= size.width - s.borderWidth || p.y >= size.height - s.borderWidth)
    }
}

extension Affine {
    func pinned(_ child: Element, in parent: Element) -> Affine {
        guard let pin = PinnedRow.holding(child, in: parent) else { return self }
        return then(.translation(0, Double(pin.dy)))
    }
}
