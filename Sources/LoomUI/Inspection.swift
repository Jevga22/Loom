import LoomCore

extension LoomView {
    public func deepestElement(at point: CGPoint, where match: (Element) -> Bool) -> Element? {
        hit(runtime.root, point, match)?.0
    }

    public func elements(where match: (Element) -> Bool, limit: Int = 256) -> [Element] {
        guard limit > 0 else { return [] }
        var out: [Element] = []
        func visit(_ element: Element) -> Bool {
            guard !element.style.hidden else { return false }
            if match(element) {
                out.append(element)
                if out.count == limit { return true }
            }
            for child in element.children where element.hostsChosenAlternative(child) {
                if visit(child) { return true }
            }
            return false
        }
        _ = visit(runtime.root)
        return out
    }

    public func deepestRenderedElement(at point: CGPoint, where match: (Element) -> Bool) -> Element? {
        func visit(_ e: Element) -> Element? {
            if e.style.hidden { return nil }
            for c in e.children.reversed() {
                if let hit = visit(c) { return hit }
            }
            guard !e.kind.isTransparent, e.rendered || e === runtime.root, match(e) else { return nil }
            return renderedFrame(e).contains(point) ? e : nil
        }
        return visit(runtime.root)
    }

    public func renderedFrame(_ e: Element) -> CGRect {
        if e.kind.isTransparent {
            let drawn = e.layoutChildren.reduce(CGRect.null) { union, child in
                let frame = renderedFrame(child)
                return frame.isEmpty ? union : union.union(frame)
            }
            if !drawn.isNull { return drawn }
        }
        if let layer = e.appKitLayer, layer.superlayer != nil, layer.isDescendant(of: content) {
            let source = layer.presentation() ?? layer
            let target = content.presentation() ?? content
            let rect = target.convert(source.bounds, from: source)
            if rect.width.isFinite && rect.height.isFinite && rect.minX.isFinite && rect.minY.isFinite { return rect }
        }
        let laid = absoluteFrame(e)
        var p = e.parent
        while let x = p {
            if x.appKitLayer != nil {
                let moved = renderedFrame(x)
                let base = absoluteFrame(x)
                return laid.offsetBy(dx: moved.minX - base.minX, dy: moved.minY - base.minY)
            }
            p = x.parent
        }
        return laid
    }

    public func outline(_ elements: [Element], color: CGColor, fill: CGColor? = nil) {
        outline([(elements, color, fill)])
    }

    public func outline(_ groups: [(elements: [Element], border: CGColor, fill: CGColor?)]) {
        content.updateInspectionOutline {
            groups.flatMap { g in
                g.elements.map { (renderedFrame($0), g.border, g.fill) }.filter { $0.0.width > 0 && $0.0.height > 0 }
            }
        }
    }
}
