import LoomGeometry

extension Element {
    var passesRowModifiers: Bool { kind.isTransparent && kind != .forEach }
    public var hasPinnedHeaders: Bool { isLazy && lazyState.pinsHeaders }

    public var pinnedHeader: (row: Element, dy: CGFloat)? {
        guard let pin = headerPin, pin.dy > 0, let row = lazyRows?[pin.index] else { return nil }
        return (row, pin.dy)
    }

    public func stickyViews(in row: Element) -> [Element] {
        guard !stickyNodes.isEmpty else { return [row] }
        var views: [Element] = [], isMixed = false
        func visit(_ e: Element) {
            for child in e.children where !child.style.hidden {
                if child.passesRowModifiers {
                    visit(child)
                } else if stickyNodes.contains(child.node) {
                    views.append(child)
                } else {
                    isMixed = true
                }
            }
        }
        visit(row)
        return isMixed && !views.isEmpty ? views : [row]
    }

    public var pinnedViews: [Element] { pinnedRow.map { stickyViews(in: $0.row) } ?? [] }

    func shift(of child: Element, by pin: (Element) -> (row: Element, dy: CGFloat)?) -> CGFloat? {
        var loop = self, row = child
        while loop.kind != .forEach {
            guard loop.kind.isTransparent, let parent = loop.parent else { return nil }
            row = loop
            loop = parent
        }
        guard let pin = pin(loop), pin.row === row, loop.stickyViews(in: row).contains(where: { $0 === child }) else { return nil }
        return pin.dy
    }

    public func pinnedShift(of child: Element) -> CGFloat? { shift(of: child) { $0.pinnedRow } }
}
