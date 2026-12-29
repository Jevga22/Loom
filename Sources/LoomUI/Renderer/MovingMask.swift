import CLoomBridge
import CLoomHost
import Foundation
import LoomCore

typealias MaskStrip = LoomMaskStrip

extension LoomMaskStrip {
    static let steps = 12

    var area: Area { Area(left: left, top: top, right: right, bottom: bottom) }

    init(area: Area, alpha: Double) {
        self.init(left: area.left, top: area.top, right: area.right, bottom: area.bottom, alpha: alpha)
    }

    static func cut(_ mask: LoomMovingMask, _ area: Area, scale: Double, by: Double = 1, from: Double = 0) -> [MaskStrip] {
        let capacity = steps * 2 + 2
        var strips = [MaskStrip](repeating: MaskStrip(), count: capacity)
        let count = loom_mask_strips(mask, MaskStrip(area: area, alpha: 0), scale, by, from, &strips, capacity)
        strips.removeLast(capacity - count)
        return strips
    }
}

extension Painter {
    func maskStrips(_ e: Element, _ c: Canvas, _ bounds: CGRect) -> [MaskStrip]? {
        guard c.t.isStraight else { return nil }
        let value = e.style.mask, shimmers = LoomMovingMask.isShimmer(value)
        let frame = shimmers && e.kind == .text ? bounds.insetBy(dx: -2, dy: -3) : bounds
        guard let mask = LoomMovingMask(value, width: frame.width, at: time) else { return nil }
        let origin = Double(frame.minX), t = c.t
        var area = t.area(frame)
        if !shimmers { (area.left, area.right) = (min(area.left, 0), max(area.right, Double(screen.width))) }
        return MaskStrip.cut(mask, area, scale: Double(max(1, scale)), by: t.a, from: origin * t.a + t.tx)
    }
}

extension LoomKeyframeMask {
    func draw(_ c: Canvas, visible: Area, _ body: (Canvas, Area) -> Void) {
        let area = c.t.area(rect)
        if rect.isEmpty || !area.touches(visible) {
            if inverted { body(c, visible) }
            return
        }
        if !inverted, radius == 0, c.t.isStraight {
            c.clipped(to: area) { body($0, visible.shared(area)) }
            return
        }
        let t = c.t, origin = t.apply(rect.origin)
        loom_reveal_begin()
        body(c, visible)
        if isContinuous { loom_smooth_corners(true) }
        _ = loom_reveal_end(Float(rect.width), Float(rect.height), Float(radius), inverted, Float(t.a), Float(t.b), Float(t.c), Float(t.d), Float(origin.x), Float(origin.y))
    }
}

struct TextReveal {
    let from: Double
    let to: Double
    let progress: Double

    func count(of total: Int) -> Int { LoomRevealSteps.count(from: from, to: to, total: total, at: progress) }
}

extension Typesetter.Placed {
    func bands(_ reveal: TextReveal, at place: CGPoint, in size: CGSize) -> [CGRect]? {
        let text = string, total = text.utf16.count, count = reveal.count(of: total)
        guard count > 0 else { return [] }
        guard count < total else { return nil }
        let letter = (text as NSString).rangeOfComposedCharacterSequence(at: count).location
        let end = Int(Typesetter.bytes(of: text, from: 0, to: letter).upperBound)
        var top: CGFloat = 0
        for line in 0..<block.lines {
            let isLast = line == block.lines - 1, metrics = block.lineMetrics[line]
            let bottom = isLast ? max(size.height, top) : place.y + origin.y + CGFloat(block.baselines[line]) + metrics.descent + max(2, metrics.leading)
            guard end < (isLast ? block.end(line) : block.start(line + 1)) else {
                top = bottom
                continue
            }
            let shown = rects(block.start(line)..<end).map { rect in
                let left = block.mirrored[line] ? place.x + rect.minX : 0
                return CGRect(x: left, y: top, width: max(0, place.x + rect.maxX - left), height: max(0, bottom - top))
            }
            return [CGRect(x: 0, y: 0, width: size.width, height: top)] + shown
        }
        return nil
    }
}

extension Painter {
    func keyframeMasks(_ e: Element, _ shown: Moving?, _ bounds: CGRect) -> [LoomKeyframeMask]? {
        if let mask = shown?.revealMask { return [mask] }
        guard let reveal = shown?.reveal else { return nil }
        return type.placed(e).bands(reveal, at: contentBounds(e, bounds).origin, in: bounds.size)?.map { LoomKeyframeMask(rect: $0) }
    }
}
