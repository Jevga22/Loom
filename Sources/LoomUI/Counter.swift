import AppKit
import LoomCore

final class CounterBox {
    struct Key: Equatable {
        let text: String
        let font: FontSpec
        let count: String?
    }

    typealias Segment = LoomCounterText.Segment

    let key: Key
    let segments: [Segment]
    let boxes: [TextBox]
    let offsets: [CGFloat]
    let advances: [CGFloat]
    let size: CGSize
    let baseline: CGFloat
    let mid: CGFloat
    let morphHeight: CGFloat

    init(key: Key, segments: [Segment], boxes: [TextBox], offsets: [CGFloat], advances: [CGFloat], size: CGSize, baseline: CGFloat, mid: CGFloat, morphHeight: CGFloat) {
        self.key = key
        self.segments = segments
        self.boxes = boxes
        self.offsets = offsets
        self.advances = advances
        self.size = size
        self.baseline = baseline
        self.mid = mid
        self.morphHeight = morphHeight
    }

    static func segments(_ text: String, count: String) -> [Segment] { LoomCounterText.segments(text, count: count) }

    static func digitSwap(_ previous: CounterBox, key: Key, segments: [Segment], box: (String) -> TextBox) -> CounterBox? {
        guard previous.boxes.count == segments.count, previous.offsets.count == segments.count, let changed = CounterRollPlan.swappedDigits(from: previous.segments, to: segments) else { return nil }
        var boxes = previous.boxes
        for i in changed { boxes[i] = box(segments[i].text) }
        return CounterBox(key: key, segments: segments, boxes: boxes, offsets: previous.offsets, advances: previous.advances, size: previous.size, baseline: previous.baseline, mid: previous.mid, morphHeight: previous.morphHeight)
    }

    static func numericValue(_ segments: [Segment]) -> Int { LoomCounterText.numericValue(segments) }
}

extension TextSystem {
    func counterBox(_ e: Element) -> CounterBox {
        let s = e.style
        var font = e.effectiveFont
        if font.monospaced != true { font.digits = true }
        let key = CounterBox.Key(text: s.text, font: font, count: s.counterCount)
        if let c = e.textLayout as? CounterBox, c.key == key { return c }
        func textKey(_ t: String) -> TextKey {
            TextKey(text: t, font: font, lineLimit: 1, align: .start, strike: false, underline: false)
        }
        let segments = CounterBox.segments(s.text, count: s.counterCount ?? s.text)
        if let previous = e.textLayout as? CounterBox, previous.key.font == font, let c = CounterBox.digitSwap(previous, key: key, segments: segments, box: { box(for: textKey($0)) }) {
            e.textLayout = c
            return c
        }
        let boxes = segments.map { box(for: textKey($0.text)) }
        let whole = box(for: textKey(s.text))
        var offsets: [CGFloat] = []
        var advances: [CGFloat] = []
        if let line = whole.lines.first {
            var u = 0
            for seg in segments {
                let a = CGFloat(CTLineGetOffsetForStringIndex(line, u, nil))
                u += seg.text.utf16.count
                offsets.append(a + whole.origins[0].x)
                advances.append(CGFloat(CTLineGetOffsetForStringIndex(line, u, nil)) - a)
            }
        } else {
            var x: CGFloat = 0
            for b in boxes { offsets.append(x); advances.append(b.size.width); x += b.size.width }
        }
        let height = boxes.reduce(whole.size.height) { max($0, $1.size.height) }
        let baseline = whole.origins.first?.y ?? boxes.first?.origins.first?.y ?? 0
        let nsFont = cachedFont(font)
        let c = CounterBox(key: key, segments: segments, boxes: boxes, offsets: offsets, advances: advances, size: CGSize(width: whole.size.width, height: height), baseline: baseline, mid: baseline - nsFont.capHeight / 2, morphHeight: nsFont.ascender - nsFont.descender)
        e.textLayout = c
        return c
    }
}

extension CounterSweeper {
    static let shared = CounterSweeper(now: { CounterLayer.clock() })
}

final class CounterLayer: LoomLayer, CounterSweepTarget {
    final class Glyph: CALayer {
        var segment: CounterBox.Segment
        var rendered: (UInt64, CGColor, CGFloat)?
        var rollEnd: CFTimeInterval = 0
        var leaveEnd: CFTimeInterval = 0
        var morphFrom: (CATransform3D, Float)?
        var morphTo: (CATransform3D, Float) = (CATransform3DIdentity, 1)

        init(segment: CounterBox.Segment) {
            self.segment = segment
            super.init()
            contentsGravity = .center
        }

        override init(layer: Any) {
            segment = (layer as? Glyph)?.segment ?? CounterBox.Segment(text: "", numeric: false)
            super.init(layer: layer)
        }

        required init?(coder: NSCoder) { fatalError() }

        override func action(forKey event: String) -> CAAction? { NSNull() }
    }

    static let duration = LoomCounterRoll.timing.duration
    static let curve = CAMediaTimingFunction(controlPoints: 0.3, 0.0, 0.2, 1.0)
    #if DEBUG
    static var clock: () -> CFTimeInterval = CACurrentMediaTime
    #else
    @inline(__always) static func clock() -> CFTimeInterval { CACurrentMediaTime() }
    #endif

    let clip: CALayer = {
        let l = CALayer()
        l.anchorPoint = .zero
        l.actions = ["position": NSNull(), "bounds": NSNull(), "sublayers": NSNull(), "contents": NSNull()]
        return l
    }()
    private var current: [Glyph] = []
    private var outgoing: [Glyph] = []
    private var box: CounterBox?
    private var color: CGColor?
    private var origin: CGPoint = .zero
    private var inset = Insets()
    private var align: Align = .start
    private var placed: CGPoint?
    private weak var placedHost: CALayer?
    private var slides = 0
    private var sweep = CounterSweep()

    var glyphCount: Int { current.count }
    var outgoingCount: Int { outgoing.filter { $0.superlayer != nil }.count }

    override func commonInit() {
        super.commonInit()
        addSublayer(clip)
    }

    func reset() {
        for g in current { g.removeFromSuperlayer() }
        for g in outgoing { g.removeFromSuperlayer() }
        clip.removeAllAnimations()
        current = []
        outgoing = []
        box = nil
        color = nil
        placed = nil
        sweep = CounterSweep()
    }

    func rerasterize() {
        guard let box = box, current.count == box.segments.count else { return }
        for (i, g) in current.enumerated() {
            g.rendered = nil
            render(g, box, i)
        }
    }

    private static func departure(_ g: Glyph, _ now: CFTimeInterval) -> CounterDeparture {
        CounterDeparture(end: g.leaveEnd, begin: g.animation(forKey: "opacity")?.beginTime, time: g.convertTime(now, from: nil))
    }

    private static func discard(_ g: Glyph) {
        g.removeAllAnimations()
        g.removeFromSuperlayer()
    }

    func sweepIfDue(_ now: CFTimeInterval) -> CFTimeInterval? {
        sweep.run(&outgoing, at: now, departure: { CounterLayer.departure($0, now) }, remove: CounterLayer.discard)
    }

    override func configure(_ e: Element, theme: LoomTheme) {
        guard let next = e.textLayout as? CounterBox else {
            reset()
            return
        }
        let style = e.style
        show(next, color: theme.color(e.effectiveForeground, default: "text"), inset: style.padding, align: style.textAlign, reversed: style.counterReversed)
    }

    func show(_ next: CounterBox, color c: CGColor, inset nextInset: Insets, align nextAlign: Align, reversed: Bool) {
        let recolor = color.map { $0 != c } ?? false
        color = c
        let previous = box
        let changed = previous.map { $0.segments != next.segments } ?? false
        let animated = changed && !recolor && previous?.key.font == next.key.font
        inset = nextInset
        align = nextAlign
        origin = place(next, in: inset, align: align)
        let absolute = CGPoint(x: frame.minX + origin.x, y: frame.minY + origin.y)
        if animated, curve == nil, let p = placed, placedHost === superlayer {
            if let dx = CounterGlyphLayout.slide(from: p, to: absolute, widest: max(previous?.size.width ?? 0, next.size.width)) {
                clip.add(CounterLayer.slide(CGPoint(x: dx, y: 0)), forKey: nextSlideKey())
            }
        }
        placed = absolute
        placedHost = superlayer
        clip.frame = CGRect(origin: origin, size: next.size)
        let now = animated ? CounterLayer.clock() : 0
        outgoing.removeAll { g in
            guard !animated || CounterLayer.departure(g, now).isOver(at: now) else { return false }
            CounterLayer.discard(g)
            return true
        }
        if !animated {
            clip.removeAllAnimations()
            for g in current where !(g.animationKeys() ?? []).isEmpty {
                g.rollEnd = 0
                g.removeAllAnimations()
                g.transform = CATransform3DIdentity
                g.opacity = 1
            }
        }
        update(next, animated: animated, reversed: reversed, now: now)
        box = next
    }

    override func layoutContent() {
        guard let box = box else { return }
        let o = place(box, in: inset, align: align)
        placed = CGPoint(x: frame.minX + o.x, y: frame.minY + o.y)
        placedHost = superlayer
        guard o != origin else { return }
        origin = o
        clip.frame = CGRect(origin: o, size: box.size)
    }

    private func place(_ box: CounterBox, in inset: Insets, align: Align) -> CGPoint {
        CounterGlyphLayout.origin(of: box.size, in: bounds.inset(by: inset), align: align)
    }

    private func nextSlideKey() -> String {
        slides &+= 1
        return "slide\(slides)"
    }

    private func render(_ g: Glyph, _ box: CounterBox, _ i: Int) {
        guard let color = color else { return }
        let b = box.boxes[i]
        let cs = contentsScale
        let layout = CounterGlyphLayout(text: b.size, offset: box.offsets[i], advance: box.advances[i], mid: box.mid, scale: cs)
        let size = layout.size, inset = layout.inset
        if g.bounds.size != size {
            g.bounds = CGRect(origin: .zero, size: size)
        }
        if g.anchorPoint != layout.anchor { g.anchorPoint = layout.anchor }
        if g.contentsScale != cs { g.contentsScale = cs; g.rendered = nil }
        if let r = g.rendered, r.0 == b.serial, r.1 == color, r.2 == layout.phase { return }
        g.rendered = (b.serial, color, layout.phase)
        if let image = TextRasterizer.shared.cached(b, color: color, size: size, scale: cs, inset: inset, align: .start, space: rasterSpace) {
            g.contents = image
            return
        }
        TextRasterizer.shared.render(b, color: color, size: size, scale: cs, inset: inset, align: .start, space: rasterSpace, async: false) { image in
            g.contents = image
        }
    }

    private static func position(_ box: CounterBox, _ i: Int) -> CGPoint {
        CGPoint(x: box.offsets[i] + box.advances[i] / 2, y: box.mid)
    }

    @inline(__always)
    static func morph(_ distance: CGFloat, height: CGFloat) -> (CATransform3D, Float) {
        TextRoll.morph(distance, height: height)
    }

    private func update(_ next: CounterBox, animated: Bool, reversed: Bool, now: CFTimeInterval) {
        let old = current
        guard !old.isEmpty else {
            current = next.segments.indices.map { make(next, $0) }
            return
        }
        let height = next.morphHeight
        let places = next.segments.enumerated().map { CounterRollPlan.Glyph(segment: $1, position: CounterLayer.position(next, $0)) }
        let plan = CounterRollPlan(from: old.map { .init(segment: $0.segment, position: $0.position, animates: $0.rollEnd > now) },
                                   leaving: outgoing.map { .init(segment: $0.segment, position: $0.position, animates: $0.animation(forKey: "opacity") != nil) },
                                   to: places, animated: animated, reversed: reversed)
        func replace(_ i: Int?, at position: CGPoint) {
            if let i { leave(old[i], direction: plan.direction, height: height, animated: animated, to: position, now: now) }
        }
        for i in plan.removed { leave(old[i], direction: plan.direction, height: height, animated: animated, to: nil, now: now) }
        current = zip(plan.steps, places).enumerated().map { j, entry in
            let (step, place) = entry
            let g: Glyph
            switch step {
            case let .keep(i):
                g = old[i]
                g.segment = place.segment
                render(g, next, j)
                move(g, to: place.position, animated: animated)
                return g
            case let .revive(i, replaced):
                replace(replaced, at: place.position)
                g = outgoing.remove(at: i)
                render(g, next, j)
            case let .enter(replaced):
                replace(replaced, at: place.position)
                g = make(next, j)
                guard animated else { return g }
                (g.transform, g.opacity) = CounterLayer.morph(plan.direction, height: height)
            }
            animate(g, to: CATransform3DIdentity, opacity: 1, now: now)
            g.rollEnd = now + CounterLayer.duration
            return g
        }
    }

    private func make(_ box: CounterBox, _ i: Int) -> Glyph {
        let g = Glyph(segment: box.segments[i])
        g.contentsScale = contentsScale
        render(g, box, i)
        g.position = CounterLayer.position(box, i)
        clip.addSublayer(g)
        return g
    }

    private func move(_ g: Glyph, to pos: CGPoint, animated: Bool) {
        let from = g.position
        guard from != pos else { return }
        g.position = pos
        if animated {
            g.add(CounterLayer.slide(CGPoint(x: from.x - pos.x, y: from.y - pos.y)), forKey: nextSlideKey())
        }
    }

    private func leave(_ g: Glyph, direction: CGFloat, height: CGFloat, animated: Bool, to pos: CGPoint?, now: CFTimeInterval) {
        guard animated else {
            g.removeFromSuperlayer()
            return
        }
        if let pos = pos { move(g, to: pos, animated: true) }
        g.rollEnd = 0
        g.leaveEnd = now + CounterLayer.duration
        let (t, _) = CounterLayer.morph(-direction, height: height)
        animate(g, to: t, opacity: 0, now: now)
        outgoing.append(g)
        let time = g.leaveEnd + CounterSweep.slack
        if sweep.plan(at: time) { CounterSweeper.shared.add(self, at: time) }
    }

    private func animate(_ g: Glyph, to transform: CATransform3D, opacity: Float, now: CFTimeInterval) {
        let (fromTransform, fromOpacity) = CounterLayer.current(g, now: now)
        g.transform = transform
        g.opacity = opacity
        g.morphFrom = (fromTransform, fromOpacity)
        g.morphTo = (transform, opacity)
        g.add(CounterLayer.basic(CounterLayer.transformTemplate, from: NSValue(caTransform3D: fromTransform), to: NSValue(caTransform3D: transform)), forKey: "transform")
        g.add(CounterLayer.basic(CounterLayer.opacityTemplate, from: fromOpacity, to: opacity), forKey: "opacity")
    }

    static func current(_ g: Glyph, now: CFTimeInterval = clock()) -> (CATransform3D, Float) {
        guard let from = g.morphFrom else { return (g.transform, g.opacity) }
        guard let begin = g.animation(forKey: "opacity")?.beginTime else {
            g.morphFrom = nil
            return (g.transform, g.opacity)
        }
        let to = g.morphTo
        guard begin > 0 else { return from }
        let elapsed = g.convertTime(now, from: nil) - begin
        guard elapsed < duration else { return to }
        let p = CGFloat(LoomCounterRoll.timing.progress(at: elapsed))
        func mix(_ a: CGFloat, _ b: CGFloat) -> CGFloat { a + (b - a) * p }
        var m = from.0
        m.m11 = mix(from.0.m11, to.0.m11)
        m.m22 = mix(from.0.m22, to.0.m22)
        m.m41 = mix(from.0.m41, to.0.m41)
        m.m42 = mix(from.0.m42, to.0.m42)
        return (m, from.1 + (to.1 - from.1) * Float(p))
    }

    private static let transformTemplate = template("transform")
    private static let opacityTemplate = template("opacity")

    private static func template(_ keyPath: String) -> CABasicAnimation {
        let a = CABasicAnimation(keyPath: keyPath)
        a.duration = duration
        a.timingFunction = curve
        return a
    }

    static func basic(_ template: CABasicAnimation, from: Any, to: Any) -> CABasicAnimation {
        template.fromValue = from
        template.toValue = to
        return template
    }

    static func basic(_ keyPath: String, from: Any, to: Any) -> CABasicAnimation {
        let a = CABasicAnimation(keyPath: keyPath)
        a.fromValue = from
        a.toValue = to
        a.duration = duration
        a.timingFunction = curve
        return a
    }

    static func slide(_ offset: CGPoint) -> CABasicAnimation {
        let a = basic("position", from: NSValue(point: offset), to: NSValue(point: .zero))
        a.isAdditive = true
        return a
    }
}
