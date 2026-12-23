import CLoomHost
import Foundation
import LoomCore

private extension Ink {
    init(_ tint: ChartTint) { self.init(rgb: tint.rgb, tint.alpha) }
}

extension Painter {
    private func pick(_ light: UInt32, _ lightAlpha: Double, _ dark: UInt32, _ darkAlpha: Double) -> Ink { palette.isDark ? Ink(rgb: dark, darkAlpha) : Ink(rgb: light, lightAlpha) }

    private func tint(_ color: KeyPath<ChartColors, ChartTint>) -> Ink { Ink(ChartColors(dark: palette.isDark)[keyPath: color]) }

    private func ink(_ series: ChartSeries, _ index: Int) -> Ink {
        (palette.isDark ? palette.ink(series.darkColor) : nil) ?? palette.ink(series.color) ?? Ink(ChartColors.fallbackSeries(index))
    }

    private func label(_ text: String, _ size: Double, _ weight: String, _ ink: Ink, tabular: Bool = false) -> TextBlock {
        type.line(text, Face(family: Palette.system, size: size, weight: Palette.weight(weight), tabular: tabular), ink)
    }

    private func put(_ block: TextBlock, _ c: Canvas, x: CGFloat, y: CGFloat) {
        c.text(block, x: Double(x), y: Double(y), width: Double(block.size.width), align: .start)
    }

    private func put(_ block: TextBlock, _ c: Canvas, centered bounds: CGRect) {
        put(block, c, x: bounds.midX - block.size.width / 2, y: bounds.midY - block.size.height / 2)
    }

    private func trace(_ shape: ChartTrace, _ c: Canvas) {
        loom_path_begin()
        switch shape {
        case let .line(points), let .polygon(points):
            for (i, p) in points.enumerated() { if i == 0 { c.move(Double(p.x), Double(p.y)) } else { c.line(Double(p.x), Double(p.y)) } }
            if case .polygon = shape { loom_path_close() }
        case let .bars(rects):
            for r in rects {
                c.move(Double(r.minX), Double(r.minY))
                c.line(Double(r.maxX), Double(r.minY))
                c.line(Double(r.maxX), Double(r.maxY))
                c.line(Double(r.minX), Double(r.maxY))
                loom_path_close()
            }
        }
    }

    private func paint(_ shape: ChartShape, _ plane: ChartPlane, _ c: Canvas, highlighting: Bool = false) {
        let ink = ink(plane.data.series[shape.seriesIndex], shape.seriesIndex).faded(c.alpha)
        let paint = ChartSeriesPaint(type: plane.type, weight: plane.weights[shape.seriesIndex], highlighting: highlighting)
        if let fillOpacity = paint.fillOpacity, let underlay = shape.underlay, case let .polygon(points) = underlay,
           let top = points.map(\.y).min(), top < plane.size.height {
            trace(underlay, c)
            loom_gradient(180)
            loom_gradient_stop(0, ink.faded(fillOpacity * ChartSeriesPaint.fillAlpha * Double(1 - max(0, top) / plane.size.height)).packed)
            loom_gradient_stop(1, ink.opaque(0).packed)
            loom_path_fill(ink.packed, false)
        }
        trace(shape.path, c)
        if case .line = shape.path {
            let width = plane.isPreview ? ChartSeriesPaint.previewLineWidth(plane.type) : ChartSeriesPaint.lineWidth
            loom_path_stroke(ink.faded(paint.opacity).packed, Float(Double(width) * c.t.magnitude), paint.isMitered ? 0 : 1, paint.isMitered ? 0 : 1)
        } else {
            loom_path_fill(ink.faded(paint.opacity).packed, false)
        }
        guard let highlight = shape.highlight else { return }
        trace(highlight, c)
        loom_path_fill(ink.packed, false)
    }

    func chart(_ e: Element, _ c: Canvas, _ bounds: CGRect) {
        let state = ChartState.of(e), options = state.options
        guard bounds.width > 1, bounds.height > 1 else { return }
        state.zoomOut = .zero
        if !options.error.isEmpty {
            let text = type.line(options.error, Face(family: Palette.system, size: 13, weight: 400), palette.ink(nil, "secondary"), width: Double(max(1, bounds.width - 32)))
            return put(text, c, centered: bounds)
        }
        if options.loading { return skeleton(options, c, bounds) }
        let plot = state.plot(bounds.size), area = plot.area
        let target = hovered === e ? plot.target(at: chartPointer) : nil
        c.clipping(area.insetBy(dx: -16, dy: -1), Radii()) { c in
            var c = c
            c.t = Affine.translation(Double(area.minX), Double(area.minY)).then(c.t)
            let highlighting = target != nil && (plot.plane.type == .bars || plot.plane.type == .stackedBars)
            for shape in plot.shapes(hovered: target) { self.paint(shape, plot.plane, c, highlighting: highlighting) }
            if plot.plane.type == .pie { self.pie(plot, state, c, hovered: target) }
        }
        if plot.plane.type != .pie { axes(plot, state, c) }
        if options.header { header(plot, state, c, bounds) }
        guard let target else { return }
        if plot.plane.type == .pie {
            tooltip(plot, state, target, at: area.width / 4, c, bounds)
        } else {
            let offset = plot.plane.type == .step && options.dualAxis ? state.data.stepInterval / 2 : 0
            let x = area.minX + plot.plane.x(state.data.x[target] - offset)
            marks(plot, state, target, at: x, c)
            tooltip(plot, state, target, at: x, c, bounds)
        }
    }

    private func pie(_ plot: ChartPlot, _ state: ChartState, _ c: Canvas, hovered: Int?) {
        let layout = ChartPieLayout(size: plot.area.size), reach = Double(layout.sliceRadius)
        for (i, slice) in plot.slices.enumerated() {
            let sector = layout.sector(slice, sliceCount: plot.slices.count, pop: i == hovered ? 1 : 0)
            let x = Double(sector.center.x), y = Double(sector.center.y)
            let count = max(1, Int(((slice.endAngle - slice.startAngle) / (.pi / 4)).rounded(.up))), turn = (slice.endAngle - slice.startAngle) / Double(count), k = 4 / 3 * tan(turn / 4) * reach
            loom_path_begin()
            c.move(x, y)
            c.line(x + cos(slice.startAngle) * reach, y + sin(slice.startAngle) * reach)
            for part in 0..<count {
                let a = slice.startAngle + Double(part) * turn, b = a + turn
                c.cubic(x + cos(a) * reach - sin(a) * k, y + sin(a) * reach + cos(a) * k, x + cos(b) * reach + sin(b) * k, y + sin(b) * reach - cos(b) * k, x + cos(b) * reach, y + sin(b) * reach)
            }
            loom_path_close()
            loom_path_fill(ink(state.data.series[slice.seriesIndex], slice.seriesIndex).faded(c.alpha).packed, false)
            guard let place = sector.label else { continue }
            let text = label(slice.percentText, Double(place.fontSize), "bold", Ink(1, 1, 1))
            put(text, c, x: place.center.x - text.size.width / 2, y: place.center.y - text.size.height / 2)
        }
    }

    private func axes(_ plot: ChartPlot, _ state: ChartState, _ c: Canvas) {
        let area = plot.area, plane = plot.plane, dual = state.options.dualAxis, series = state.data.series
        let paint = ChartAxisPaint(type: plane.type, dualAxis: dual, seriesCount: series.count), colors = ChartColors(dark: palette.isDark)
        let active = ChartAxisLayout.activeGridTicks(leftTicks: plot.leftTicks, leftRange: plane.left, rightTicks: plot.rightTicks, rightRange: plane.right,
                                                     dualAxis: dual, leftVisible: state.mask.first ?? true)
        let grid = ChartAxisLayout.gridFrames(ticks: active.ticks, range: active.range, plotRect: area, scale: max(1, scale))
        for line in grid.lines { c.fill(line, Ink(colors[paint.grid])) }
        c.fill(grid.baseline, Ink(colors[paint.baseline]))
        let gray = palette.ink(nil, "secondary")
        func column(_ ticks: [ChartYTick], _ range: ClosedRange<Double>, _ index: Int?, currency: String, trailing: Bool) {
            let ink = index.map { self.ink(series[$0], $0) } ?? gray
            for tick in ticks {
                let text = label(tick.label, 11, "regular", ink), layout = ChartAxisLabelLayout(textSize: text.size, hasIcon: !currency.isEmpty)
                guard let frame = ChartAxisLayout.yTickLabelFrame(value: tick.value, range: range, plotRect: area, labelSize: layout.size, rightAligned: trailing) else { continue }
                if !currency.isEmpty { coin(currency, c, x: frame.minX + layout.iconOrigin.x, y: frame.minY + layout.iconOrigin.y, ink) }
                put(text, c, x: frame.minX + layout.textX, y: frame.minY + 0.5)
            }
        }
        column(plot.leftTicks, plane.left, paint.leftSeries, currency: state.options.currency, trailing: false)
        column(plot.rightTicks, plane.right ?? plane.left, paint.rightSeries, currency: "", trailing: true)
        for tick in plot.xTicks {
            let text = label(tick.label, 11, "regular", gray), layout = ChartAxisLabelLayout(textSize: text.size, hasIcon: false)
            let frame = ChartAxisLayout.xTickLabelFrame(value: tick.x, plotXMin: plane.data.xMin - ChartPlane.leading(plane.data, plane.type), xMax: plane.data.xMax,
                                                        visibleRange: plane.range, plotRect: area, labelSize: layout.size)
            put(text, c, x: frame.minX + layout.textX, y: frame.minY + 0.5)
        }
    }

    private func header(_ plot: ChartPlot, _ state: ChartState, _ c: Canvas, _ bounds: CGRect) {
        if !plot.title.isEmpty { put(label(plot.title, 14, "bold", palette.ink(nil, "text")), c, centered: CGRect(x: 0, y: -1, width: bounds.width, height: 40)) }
        guard state.isZoomed else { return }
        let glass = state.options.style.isGlass, text = label("‹ " + state.options.strings.zoomOut, 12, "semibold", palette.ink(nil, glass ? "text" : "accent"))
        let button = CGRect(x: 12, y: 7, width: text.size.width + 20, height: 26)
        if glass { c.fill(button, Radii(13), tint(\.zoomOutBackground), border: 1, borderInk: tint(\.zoomOutBorder)) }
        put(text, c, centered: button)
        state.zoomOut = button
    }

    private func marks(_ plot: ChartPlot, _ state: ChartState, _ index: Int, at x: CGFloat, _ c: Canvas) {
        let area = plot.area, plane = plot.plane
        guard plane.type != .bars, plane.type != .stackedBars else { return }
        c.fill(CGRect(x: x.rounded(.down), y: area.minY, width: 1, height: area.height), tint(\.baseLine))
        guard plane.type == .line || plane.type == .area || plane.type == .step else { return }
        for (i, series) in state.data.series.enumerated() where state.mask[i] {
            let y = area.minY + plane.y(series.values[index], plane.axis(i))
            c.fill(CGRect(x: x - 5, y: y - 5, width: 10, height: 10), Radii(5), palette.ink(nil, "card"), border: 2, borderInk: ink(series, i))
        }
    }

    private func tooltip(_ plot: ChartPlot, _ state: ChartState, _ index: Int, at anchor: CGFloat, _ c: Canvas, _ bounds: CGRect) {
        let options = state.options, glass = options.style.isGlass, kind = plot.plane.type, series = state.data.series
        let content = kind == .pie
            ? ChartTooltip(data: state.data, options: options, zoomed: state.isZoomed, pieSeries: plot.slices[index].seriesIndex, sum: plot.slices[index].sum)
            : ChartTooltip(data: state.data, type: kind, options: options, visible: state.mask, zoomed: state.isZoomed, index: index)
        guard let content else { return }
        let text = palette.ink(nil, "text"), gray = palette.ink(nil, "secondary"), soft = glass ? text.faded(0.75) : gray
        let inks = content.rows.map { row in
            switch row.tone {
            case let .series(i): ink(series[i], i)
            case .text: text
            }
        }
        func bold(_ text: String, _ ink: Ink) -> TextBlock { label(text, 12, "bold", ink, tabular: glass) }
        let head = content.title.isEmpty ? nil : bold(content.title, glass ? text : gray)
        let names = content.rows.map { label($0.label, 12, "regular", soft) }, values = zip(content.rows, inks).map { bold($0.value, $1) }
        let layout = ChartTooltipLayout(content, glass: glass, titleWidth: head?.size.width ?? 0, labelWidths: names.map(\.size.width), valueWidths: values.map(\.size.width))
        let x = ChartTooltipLayout.originX(anchor: anchor, width: layout.size.width, containerWidth: bounds.width)
        let box = CGRect(origin: CGPoint(x: x.rounded(.down), y: plot.area.minY + 5), size: layout.size)
        let radius = Double(layout.cornerRadius)
        c.shadow(box, radius: radius, dx: 0, dy: 2, blur: 8, tint(\.tooltipShadow))
        c.fill(box, Radii(radius), palette.ink(nil, "card").faded(ChartColors(dark: palette.isDark).tooltipOpacity), border: 1, borderInk: tint(\.tooltipBorder))
        func write(_ block: TextBlock, _ x: CGFloat, _ y: CGFloat) {
            put(block, c, x: box.minX + x, y: box.minY + y + ChartTooltipLayout.baseline - CGFloat(block.baselines.first ?? 0))
        }
        if let head { write(head, layout.titleX, layout.titleY) }
        if content.showsArrow { write(bold("›", gray), layout.arrowX, layout.titleY) }
        for (i, row) in content.rows.enumerated() {
            let y = layout.rowY(i), x = layout.valueTrailing - values[i].size.width
            if !row.share.isEmpty {
                let share = bold(row.share, soft)
                write(share, layout.shareTrailing - share.size.width, y)
            }
            write(names[i], layout.labelX, y)
            if !row.currency.isEmpty { coin(row.currency, c, x: box.minX + x - ChartTooltipLayout.currencyAdvance, y: box.minY + y + 4, inks[i]) }
            write(values[i], x, y)
        }
    }

    private func coin(_ currency: String, _ c: Canvas, x: CGFloat, y: CGFloat, _ ink: Ink) {
        guard let icon = ChartCurrencyIcon(currency: currency) else { return }
        var c = c
        c.t = Affine.translation(Double(x), Double(y)).then(c.t)
        loom_path_begin()
        var last = CGPoint.zero
        for step in icon.outlines.joined() {
            switch step {
            case let .move(point):
                c.move(Double(point.x), Double(point.y))
                last = point
            case let .line(point):
                c.line(Double(point.x), Double(point.y))
                last = point
            case let .curve(point, control):
                c.cubic(Double(last.x + (control.x - last.x) * 2 / 3), Double(last.y + (control.y - last.y) * 2 / 3),
                        Double(point.x + (control.x - point.x) * 2 / 3), Double(point.y + (control.y - point.y) * 2 / 3), Double(point.x), Double(point.y))
                last = point
            case .close: loom_path_close()
            }
        }
        switch icon.paint {
        case let .stroke(width): loom_path_stroke(ink.faded(c.alpha).packed, Float(Double(width) * c.t.magnitude), 0, 1)
        case let .fill(tint): loom_path_fill(Ink(tint).faded(c.alpha).packed, false)
        }
    }

    private func skeleton(_ options: ChartOptions, _ c: Canvas, _ bounds: CGRect) {
        let base = tint(\.skeletonBase), shine = tint(\.skeletonShine)
        let phase = options.animated ? time.truncatingRemainder(dividingBy: 1.35) / 1.35 * 2 - 0.5 : 0.5
        func bone(_ rect: CGRect, _ radius: Double) {
            func ink(_ x: CGFloat) -> Ink { base.mixed(shine, max(0, 1 - abs(Double(x / bounds.width) - phase) * 2)) }
            let from = rect.minX / bounds.width, to = rect.maxX / bounds.width
            let bends = [phase - 0.5, phase, phase + 0.5].filter { $0 > Double(from) && $0 < Double(to) }.map { CGFloat($0) }
            let stops = ([from] + bends + [to]).map { (at: Double(($0 - from) / (to - from)), ink: ink($0 * bounds.width)) }
            c.fill(rect, Radii(radius).clamped(rect.size), nil, gradient: Gradient(stops: stops, angle: 90))
        }
        let width = max(40, bounds.width - 32), bar = max(4, (width - 90) / 16)
        bone(CGRect(x: ((bounds.width - 140) / 2).rounded(.down), y: 14, width: 140, height: 14), 7)
        for (i, share) in [0.32, 0.52, 0.44, 0.72, 0.61, 0.85, 0.54, 0.68, 0.92, 0.64, 0.48, 0.77, 0.58, 0.83, 0.69, 0.45].enumerated() {
            bone(CGRect(x: 16 + CGFloat(i) * (bar + 6), y: 214 - 162 * share, width: bar, height: 162 * share), 4)
        }
        bone(CGRect(x: 16, y: 251, width: width, height: 46), 9)
        for chip in type.chips([String](repeating: "Series", count: options.skeletonSeries), width: bounds.width).frames {
            bone(chip.offsetBy(dx: 0, dy: ChartLegendLayout.baseCardContentHeight), 15)
        }
        if options.animated { again(1.0 / 60) }
    }

    func chartPreview(_ e: Element, _ c: Canvas, _ bounds: CGRect) {
        let state = ChartState.of(e), data = state.zoom?.data ?? state.data, glass = state.options.style.isGlass
        let kind: ChartType = state.zoom != nil || state.type == .bars ? .stackedBars : state.type == .pie ? .percent : state.type
        let area = ChartState.preview(bounds.size), radii = Radii(glass ? 9 : 6)
        guard bounds.width > 1, bounds.height > 1 else { return }
        let low = area.minX + CGFloat(state.range.lowerBound) * area.width, high = area.minX + CGFloat(state.range.upperBound) * area.width
        c.clipping(area, radii) { c in
            if !data.isEmpty {
                var inner = c
                inner.t = Affine.translation(Double(area.minX), Double(area.minY)).then(c.t)
                let plane = state.previewPlane(data, kind, area.size)
                for shape in plane.shapes { self.paint(shape, plane.plane, inner) }
            }
            let shade = self.palette.ink(nil, "track").opaque(glass ? 0.64 : 0.4)
            c.fill(CGRect(x: area.minX, y: area.minY, width: low + 10 - area.minX, height: area.height), radii, shade)
            c.fill(CGRect(x: high - 10, y: area.minY, width: area.maxX - high + 10, height: area.height), radii, shade)
        }
        c.fill(CGRect(x: low, y: area.minY, width: high - low, height: area.height), radii, nil, border: 1.5, borderInk: tint(\.previewFrame))
        let handle = glass ? CGSize(width: 8, height: max(0, area.height - 8)) : CGSize(width: 2, height: 16)
        for x in [low + 4, high - 4 - handle.width] {
            let rect = CGRect(origin: CGPoint(x: x, y: area.minY + ((area.height - handle.height) / 2).rounded(.down)), size: handle)
            guard glass else {
                c.fill(rect, Radii(1), Ink(1, 1, 1))
                continue
            }
            c.shadow(rect, radius: 4, dx: 0, dy: 0.5, blur: 1.5, Ink(0, 0, 0, palette.isDark ? 0.35 : 0.18))
            c.fill(rect, Radii(4), tint(\.previewHandle), border: 0.5, borderInk: pick(0, 0.1, 0xffffff, 0.2))
        }
    }

    func chartLegend(_ e: Element, _ c: Canvas, _ bounds: CGRect) {
        let state = ChartState.of(e), glass = state.options.style.isGlass
        for (i, (series, chip)) in zip(state.data.series, type.chips(state.data.series.map(\.name), width: bounds.width).frames).enumerated() {
            let on = state.mask[i], ink = ink(series, i), radius = glass ? Double(chip.height / 2) : 6
            let edge = !glass ? ink : on ? Ink(1, 1, 1, palette.isDark ? 0.22 : 0.38) : ink.faded(0.55)
            c.fill(chip, Radii(radius), on ? ink : nil, border: glass || !on ? 1 : 0, borderInk: edge)
            if glass, on {
                let sheen = Gradient(stops: [(0, Ink(1, 1, 1, 0.24)), (0.6, Ink(1, 1, 1, 0)), (1, Ink(1, 1, 1, 0))], angle: 180)
                c.fill(chip.insetBy(dx: 1, dy: 1), Radii(radius - 1), nil, gradient: sheen)
            }
            let name = ChartLegendLayout.fittedTitle(series.name, width: bounds.width) { type.line($0, Typesetter.chip, Ink(0, 0, 0)).size.width }
            put(type.line(on ? "✓ " + name : name, Typesetter.chip, on ? Ink(1, 1, 1) : ink), c, centered: chip)
        }
    }
}
