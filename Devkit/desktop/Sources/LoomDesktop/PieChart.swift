import CLoomHost
import Foundation
import LoomCore

struct PieChartFade {
    private static let duration = 0.2
    private static let curve = LoomTimingCurve(.named("easeOut"))
    private var from = 0.0
    private var to = 0.0
    private var start = 0.0

    func value(at time: Double) -> Double { isRunning(at: time) ? from + (to - from) * Self.curve.value(at: max(0, (time - start) / Self.duration)) : to }

    func isRunning(at time: Double) -> Bool { from != to && time < start + Self.duration }

    mutating func show(_ shown: Bool, at time: Double) {
        guard to != (shown ? 1 : 0) else { return }
        from = value(at: time)
        to = shown ? 1 : 0
        start = time
    }
}

final class PieChart {
    typealias Model = PieChartModel<Ink, Value, String>

    private struct Key: Equatable {
        let style: UInt64
        let palette: Int
    }

    private(set) var model = Model()
    private(set) var sectors: [PieChartSector] = []
    private(set) var total: CGFloat = 0
    private(set) var hovered: String?
    private(set) var bubble: (badge: Value, origin: CGPoint)?
    private(set) var fade = PieChartFade()
    private(set) var roll: LoomCounterRoll?
    private var countUp = PieChartCountUp()
    private var hover = PieChartHover()
    private var size = CGSize.zero
    private var key: Key?
    private var dismissed: CGPoint?
    private var pointer: CGPoint?
    private var label: (text: String, line: LoomCounterRoll.Line?)?

    static func of(_ e: Element) -> PieChart {
        let chart = e.renderObject as? PieChart ?? PieChart()
        e.renderObject = chart
        return chart
    }

    var layout: PieChartLayout { PieChartLayout(size: size, strokeWidth: model.strokeWidth) }

    func update(_ e: Element, _ palette: Palette, _ generation: Int, size: CGSize, pointer: CGPoint?, still: Bool, at time: Double) {
        let key = Key(style: UInt64(e.styleStamp), palette: generation)
        self.size = size
        if key != self.key {
            let previous = model, started = self.key != nil
            self.key = key
            model = Self.model(e, palette)
            if !still { countUp.begin(model, from: previous, animated: started, at: time) }
        }
        if still { countUp.cancel() } else { _ = countUp.advance(model, to: time) }
        let ids = model.items.map(\.id)
        if hover.ids != ids { hover.retarget(ids, selected: hovered, at: time) }
        lay(at: time)
        if pointer != dismissed { dismissed = nil }
        self.pointer = pointer
        let item = pointer.flatMap { model.item(at: $0, size: size, slice: slice) }
        if item?.id != hovered {
            hovered = item?.id
            hover.retarget(ids, selected: hovered, at: time)
        }
        let badge = dismissed == nil ? item?.badge : nil
        if let badge, let slice = item.flatMap({ slice($0.id) }) { bubble = (badge, layout.tooltipOrigin(slice)) }
        fade.show(badge != nil, at: time)
        if fade.value(at: time) == 0, badge == nil, !fade.isRunning(at: time) { bubble = nil }
    }

    private static func model(_ e: Element, _ palette: Palette) -> Model {
        let s = e.style
        var model = Model(items: Model.items(s.steps, color: { palette.ink($0, "accent") }, badge: { $0 }, particle: { $0 }))
        model.text = s.text
        model.stroke = palette.ink(s.borderColor, "background")
        model.strokeWidth = s.lineWidth ?? 1
        model.textColor = palette.ink(s.foreground, "text")
        model.labelColor = palette.ink(s.tint, "white")
        return model
    }

    private func lay(at time: Double) {
        let frame = hover.frame(at: time)
        (sectors, total) = layout.sectors(model, counting: countUp.counts) { hover.shrink($0, frame: frame) }
    }

    func slice(_ id: String) -> LoomPieChartSimulation.SliceRange? {
        sectors.last { model.items[$0.index].id == id }.map { LoomPieChartSimulation.SliceRange(id: id, start: Double($0.start), end: Double($0.end)) }
    }

    func click(at point: CGPoint) -> String? {
        dismissed = pointer
        return model.click(at: point, size: size, slice: slice)
    }

    func isMoving(at time: Double) -> Bool {
        countUp.isRunning || hover.isRunning(at: time) || fade.isRunning(at: time) || roll != nil
    }

    func show(_ text: String, _ line: LoomCounterRoll.Line?, still: Bool, at time: Double) {
        defer { label = (text, line) }
        if roll?.isRunning(at: time) == false || still { roll = nil }
        guard let label, label.text != text else { return }
        guard !still, let from = label.line, let line else {
            roll = nil
            return
        }
        var next = roll ?? LoomCounterRoll(from)
        next.change(to: line, reversed: false, at: time)
        roll = next
    }
}

extension Painter {
    func pieChart(_ e: Element, _ c: Canvas, _ bounds: CGRect) {
        guard bounds.width > 1, bounds.height > 1 else { return }
        let chart = PieChart.of(e)
        chart.update(e, palette, type.generation, size: bounds.size, pointer: hovered === e ? chartPointer : nil, still: reducesMotion, at: time)
        let layout = chart.layout, model = chart.model, moved = c.moved(Double(layout.chartFrame.minX), Double(layout.chartFrame.minY), opacity: 1)
        for sector in chart.sectors { slice(sector, model, layout, moved) }
        for sector in chart.sectors {
            if let name = model.items[sector.index].particle { drift(name, in: sector, layout, moved) }
            guard let text = layout.percentage(sector.count, total: chart.total) else { continue }
            let (size, center) = layout.label(sector.middle, sector.radius), block = type.line(text, Self.pieFace(Double(size)), model.labelColor ?? Ink(1, 1, 1))
            moved.text(block, x: Double(center.x - block.size.width / 2), y: Double(center.y - block.size.height / 2), width: Double(block.size.width), align: .start)
        }
        sum(chart, e, c, bounds)
        if let bubble = chart.bubble { badge(bubble.badge, at: bubble.origin, e, c.moved(0, 0, opacity: chart.fade.value(at: time))) }
        if chart.isMoving(at: time) { again(1.0 / 60) }
    }

    private static func pieFace(_ size: Double) -> Face { Face(family: Palette.rounded, size: size, weight: Palette.weight("bold")) }

    private func slice(_ sector: PieChartSector, _ model: PieChart.Model, _ layout: PieChartLayout, _ c: Canvas) {
        let x = Double(layout.center.x), y = Double(layout.center.y), start = Double(sector.start), end = Double(sector.end)
        let inner = Double(layout.innerRadius), outer = Double(sector.radius), ink = model.items[sector.index].color
        func ring(_ radius: Double, _ ink: Ink) {
            guard radius > inner else { return }
            loom_path_begin()
            c.move(x + cos(start) * radius, y + sin(start) * radius)
            c.sweep(x, y, radius, start, end)
            c.line(x + cos(end) * inner, y + sin(end) * inner)
            c.sweep(x, y, inner, end, start)
            loom_path_close()
            loom_path_fill(ink.faded(c.alpha).packed, false)
        }
        if ink.a * c.alpha < 1 {
            ring(outer, ink)
        } else {
            let bands = PieChartShade.bands(outer: outer)
            for band in bands { ring(band.radius, ink.mixed(ink.shaded(0.96), band.shade)) }
        }
        guard let stroke = model.stroke, model.strokeWidth > 0 else { return }
        let half = Double(model.strokeWidth) / 2, width = Float(half * c.t.magnitude), packed = stroke.faded(c.alpha).packed
        for (angle, side) in [(start, 1.0), (end, -1.0)] {
            let dx = -sin(angle) * side * half / 2, dy = cos(angle) * side * half / 2
            loom_path_begin()
            c.move(x + cos(angle) * inner + dx, y + sin(angle) * inner + dy)
            c.line(x + cos(angle) * outer + dx, y + sin(angle) * outer + dy)
            loom_path_stroke(packed, width, 0, 0)
        }
        loom_path_begin()
        c.move(x + cos(start) * (outer - half / 2), y + sin(start) * (outer - half / 2))
        c.sweep(x, y, outer - half / 2, start, end)
        loom_path_stroke(packed, width, 0, 1)
    }

    private func drift(_ name: String, in sector: PieChartSector, _ layout: PieChartLayout, _ c: Canvas) {
        guard let art = images.art(name), let base = images.size(name) else { return }
        let turn = 2 * Double.pi / Double(PieChartParticles.instances), now = reducesMotion ? 0 : time
        for copy in 0..<PieChartParticles.instances {
            for track in PieChartParticles.tracks {
                let (life, distance) = track.at(now + PieChartParticles.lead - Double(copy) * PieChartParticles.delay)
                let size = CGSize(width: base.width * life.scale, height: base.height * life.scale), reach = max(size.width, size.height) / 2
                let angle = Double(copy) * turn + atan2(Double(track.direction.y), Double(track.direction.x))
                guard PieChartShade.holds(sector, angle: angle, distance: distance, reach: reach) else { continue }
                var c = c
                c.alpha *= Double(life.alpha)
                c.t = Affine.translation(-Double(layout.center.x), -Double(layout.center.y)).then(.rotation(Double(copy) * turn))
                    .then(.translation(Double(layout.center.x), Double(layout.center.y))).then(c.t)
                let place = track.point(distance), rect = CGRect(x: place.x - size.width / 2, y: place.y - size.height / 2, width: size.width, height: size.height)
                switch art {
                case let .vector(vector, _): c.vector(vector, rect, current: palette.ink(nil, "text"), tint: nil)
                case let .bitmap(id, _): _ = c.image(id, rect, picture: rect, Radii(), time: time, tint: nil)
                }
            }
        }
        if !reducesMotion { again(1.0 / 60) }
    }

    private func sum(_ chart: PieChart, _ e: Element, _ c: Canvas, _ bounds: CGRect) {
        let text = chart.model.text, ink = chart.model.textColor ?? palette.ink(nil, "text"), limit = chart.layout.innerRadius * 2
        var size = 15.0, block = type.line(text, Self.pieFace(size), ink)
        while block.size.width > limit, size > 1 {
            size -= 1
            block = type.line(text, Self.pieFace(size), ink)
        }
        let origin = CGPoint(x: ((bounds.width - block.size.width) / 2).rounded(), y: ((bounds.height - block.size.height) / 2).rounded())
        let segments = LoomCounterText.segments(text, count: text)
        let ends = segments.reduce(into: [0]) { $0.append($0[$0.count - 1] + $1.text.utf8.count) }
        let line = type.edges(block, ends).flatMap { edges in edges.last.flatMap { LoomCounterRoll.Line(segments: segments, edges: edges, width: $0, origin: Double(origin.x)) } }
        chart.show(text, line, still: reducesMotion, at: time)
        guard !text.isEmpty || chart.roll != nil else { return }
        let content = Typesetter.Content(spans: [Span(text: text, face: Self.pieFace(size), ink: ink)], marks: [], tint: ink)
        let placed = Typesetter.Placed(content: content, block: block, align: .start, width: Double(block.size.width), origin: origin)
        guard let roll = chart.roll else { return draw(placed, e, c) }
        for glyph in roll.glyphs(at: time) where glyph.pose.opacity > 0 { draw(glyph, of: placed, c) }
    }

    private func badge(_ value: Value, at center: CGPoint, _ e: Element, _ c: Canvas) {
        guard c.alpha > 0, let placed = type.badge(value) else { return }
        let size = CGSize(width: placed.block.size.width.rounded(.up) + 16, height: placed.block.size.height.rounded(.up) + 10)
        let box = CGRect(x: center.x - size.width / 2, y: center.y - size.height / 2, width: size.width, height: size.height)
        c.fill(box, Radii(10).clamped(size), palette.ink(nil, "card").faded(0.95))
        draw(placed, e, c.moved(Double(box.minX) + 8, Double(box.minY) + 5, opacity: 1))
    }
}

enum PieChartShade {
    private static let steps = 4

    static func shade(_ radius: Double) -> Double {
        let place = radius / 100
        return place < 0.65 ? min(1, (0.65 - place) / 0.15) : max(0, min(1, (place - 0.85) / 0.15))
    }

    static func bands(outer: Double) -> [(radius: Double, shade: Double)] {
        let parts: [Double] = (0...steps).map { 15 * Double($0) / Double(steps) }
        let edges: [Double] = parts.map { 50 + $0 } + parts.map { 85 + $0 }
        let radii = edges.filter { $0 < outer } + [outer]
        return radii.indices.reversed().map { i in
            let middle = i == 0 ? radii[i] : (radii[i - 1] + radii[i]) / 2
            return (radii[i], shade(middle))
        }
    }

    static func holds(_ sector: PieChartSector, angle: Double, distance: CGFloat, reach: CGFloat) -> Bool {
        guard distance + reach <= sector.radius else { return false }
        let margin = Double(reach / distance), start = Double(sector.start) + margin, end = Double(sector.end) - margin
        guard Double(sector.end - sector.start) < 2 * .pi - 1e-6 else { return true }
        guard start < end else { return false }
        return (-1...2).contains { turn in
            let place = angle + 2 * Double.pi * Double(turn)
            return place >= start && place <= end
        }
    }
}

extension Canvas {
    func sweep(_ x: Double, _ y: Double, _ radius: Double, _ from: Double, _ to: Double) {
        let count = max(1, Int((abs(to - from) / (.pi / 4)).rounded(.up))), step = (to - from) / Double(count), k = 4.0 / 3 * tan(step / 4) * radius
        for i in 0..<count {
            let a = from + Double(i) * step, b = a + step
            cubic(x + cos(a) * radius - sin(a) * k, y + sin(a) * radius + cos(a) * k, x + cos(b) * radius + sin(b) * k, y + sin(b) * radius - cos(b) * k, x + cos(b) * radius, y + sin(b) * radius)
        }
    }
}
