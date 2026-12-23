import Foundation

struct FindClipLayer {
    struct Placement {
        var zero = CGPoint.zero
        var x = CGPoint(x: 1, y: 0)
        var y = CGPoint(x: 0, y: 1)
        var bounds: CGRect

        var isUpright: Bool { abs(x.y - zero.y) < 0.0001 && abs(y.x - zero.x) < 0.0001 }
    }

    var isRoot = false
    var isPlain = true
    var clips = false
    var scrolls = false
    var cornerRadius: CGFloat = 0
    var placement: () -> Placement
}

enum FindClip {
    static func rect<Layers: Sequence>(_ source: CGRect, through layers: Layers, viewport: Bool) -> CGRect? where Layers.Element == FindClipLayer {
        var clip = source, scrolled = false
        for layer in layers {
            guard layer.isPlain else { return nil }
            if layer.scrolls { scrolled = true }
            let holds = !layer.scrolls && !(layer.isRoot && scrolled)
            if layer.clips && (viewport || holds) {
                guard layer.cornerRadius == 0 else { return nil }
                let placement = layer.placement()
                guard placement.isUpright else { return nil }
                clip = clip.intersection(placement.bounds)
            }
            if layer.isRoot { return clip }
        }
        return nil
    }
}

extension CGRect {
    func cut(to clip: CGRect) -> CGRect? {
        let rect = intersection(clip)
        return rect.isNull || rect.isEmpty ? nil : rect
    }
}

extension LoomFindGlyph {
    func moved(by offset: CGPoint, visibleIn clip: CGRect) -> LoomFindGlyph? {
        let moved = rect.offsetBy(dx: offset.x, dy: offset.y)
        guard moved.width == 0 else { return moved.cut(to: clip).map { LoomFindGlyph(range: range, rect: $0, line: line) } }
        return clip.contains(CGPoint(x: moved.minX, y: moved.midY)) ? LoomFindGlyph(range: range, rect: moved, line: line) : nil
    }
}
