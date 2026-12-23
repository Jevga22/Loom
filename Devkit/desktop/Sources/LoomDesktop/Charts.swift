import Foundation
import LoomCore

typealias ChartShape = ChartSeriesPath<ChartTrace>
typealias ChartShapes = ChartPlotLayout<ChartTraces>

enum ChartTrace: Equatable {
    case line([CGPoint])
    case polygon([CGPoint])
    case bars([CGRect])
}

enum ChartTraces: ChartPathBuilder {
    static func polyline(_ points: [CGPoint], closed: Bool) -> ChartTrace { closed ? .polygon(points) : .line(points) }
    static func outline(_ line: ChartTrace, step: Bool) -> ChartTrace { line }
    static func underlay(_ line: ChartTrace, end: CGPoint, start: CGPoint) -> ChartTrace? {
        guard case let .line(points) = line else { return nil }
        return .polygon(points + [end, start])
    }
    static func rectangles(_ rects: [CGRect]) -> ChartTrace { .bars(rects) }
    static func rectangle(_ rect: CGRect) -> ChartTrace { .bars([rect]) }
}

struct ChartPlane {
    let data: ChartData
    let type: ChartType
    let size: CGSize
    let range: ClosedRange<Double>
    let left: ClosedRange<Double>
    let right: ClosedRange<Double>?
    let mask: [Bool]
    let isPreview: Bool
    let low: Double
    let high: Double

    init(_ data: ChartData, _ type: ChartType, size: CGSize, range: ClosedRange<Double>, left: ClosedRange<Double>, right: ClosedRange<Double>?, mask: [Bool], isPreview: Bool = false) {
        (self.data, self.type, self.size, self.range, self.left, self.right, self.mask, self.isPreview) = (data, type, size, range, left, right, mask, isPreview)
        let start = data.xMin - Self.leading(data, type), span = max(1e-9, data.xMax - start)
        low = start + range.lowerBound * span
        high = start + range.upperBound * span
    }

    static func leading(_ data: ChartData, _ type: ChartType) -> Double { type.usesTrailingBuckets ? data.stepInterval : 0 }

    func x(_ value: Double) -> CGFloat { CGFloat((value - low) / max(1e-9, high - low)) * size.width }

    func y(_ value: Double, _ range: ClosedRange<Double>) -> CGFloat {
        size.height - CGFloat((value - range.lowerBound) / max(1e-9, range.upperBound - range.lowerBound)) * size.height
    }

    func axis(_ series: Int) -> ClosedRange<Double> { series == 1 ? right ?? left : left }

    func shapes(_ layout: ChartShapes, hovered: Int? = nil) -> [ChartShape] {
        layout.makePaths(ChartPlotInput(data: data, type: type, size: size, scale: 2, range: range, left: left, right: right, weights: weights,
                                        hoveredIndex: hovered, preview: isPreview))
    }

    var weights: [Double] { mask.map { $0 ? 1 : 0 } }
}

struct ChartPlot {
    struct Key: Equatable {
        let size: CGSize
        let range: ClosedRange<Double>
        let mask: [Bool]
        let options: ChartOptions
    }

    let area: CGRect
    let plane: ChartPlane
    private let layout = ChartShapes()
    private let shapes: [ChartShape]
    var slices: [ChartPieSlice] = []
    var leftTicks: [ChartYTick] = []
    var rightTicks: [ChartYTick] = []
    var xTicks: [ChartXTick] = []
    let title: String

    init(_ state: ChartState, _ size: CGSize) {
        let options = state.options, data = state.data, type = state.shownType, range = state.range, mask = state.mask
        let top: CGFloat = options.header ? 40 : 12
        area = CGRect(x: 16, y: top, width: max(1, size.width - 32), height: max(1, size.height - top - 35))
        guard type != .pie else {
            let selected = state.zoom.map { ChartMath.pagedIndex(center: (range.lowerBound + range.upperBound) / 2, count: $0.count) }
            slices = ChartMath.pieSlices(data: state.zoom ?? data, visible: mask, range: range, selectedIndex: selected)
            plane = ChartPlane(data, type, size: area.size, range: range, left: 0...1, right: nil, mask: mask)
            shapes = []
            title = options.title.isEmpty ? selected.flatMap { index in state.zoom.map { ChartMath.formatDayTitle($0.x[index]) } } ?? Self.title(state) : options.title
            return
        }
        let scales = ChartScales(data: data, type: type, options: options, visible: mask, range: range, plotHeight: area.height)
        leftTicks = scales.leftTicks
        rightTicks = scales.rightTicks
        xTicks = ChartMath.horizontalTicks(x: data.x, plotWidth: area.width, sideInset: area.minX, xFormat: options.xFormat, stepInterval: data.stepInterval, range: range, type: type)
        plane = ChartPlane(data, type, size: area.size, range: range, left: scales.left.range, right: scales.right?.range, mask: mask)
        shapes = data.isEmpty ? [] : plane.shapes(layout)
        title = options.title.isEmpty ? Self.title(state) : options.title
    }

    private static func title(_ state: ChartState) -> String {
        ChartMath.formatRangeTitle(x: state.data.x, range: state.range, xFormat: state.options.xFormat, stepInterval: state.data.stepInterval, type: state.shownType, dualAxis: state.options.dualAxis)
    }

    func shapes(hovered: Int?) -> [ChartShape] {
        guard let hovered, plane.type == .bars || plane.type == .stackedBars else { return shapes }
        return plane.shapes(layout, hovered: hovered)
    }

    func target(at p: CGPoint) -> Int? {
        let data = plane.data
        if plane.type == .pie {
            let pie = ChartPieLayout(size: area.size)
            return ChartMath.hitTestPie(point: CGPoint(x: p.x - area.minX, y: p.y - area.minY), center: pie.center, radius: pie.radius, slices: slices)
        }
        guard !data.isEmpty, area.insetBy(dx: -8, dy: 0).contains(p) else { return nil }
        return ChartMath.hitTestCartesian(x: data.x, range: plane.range, normalizedX: Double((p.x - area.minX) / area.width), stepInterval: data.stepInterval,
                                          stepMidpointOffset: plane.type == .bars || plane.type == .stackedBars || (plane.type == .step && plane.right != nil),
                                          leadingInterval: ChartPlane.leading(data, plane.type))?.index
    }
}

final class ChartState {
    private(set) var data = ChartData.empty
    private(set) var type = ChartType.line
    private(set) var options = ChartOptions()
    private(set) var range = 0.0...1.0
    private(set) var mask: [Bool] = []
    private(set) var zoom: ChartData?
    var zoomOut = CGRect.zero
    private let cache: ChartDataCache
    private var givenRange = Value.null
    private var givenSeries = Value.null
    private var pickedRange: ClosedRange<Double>?
    private var pickedSeries: [String]?
    private var overview: ClosedRange<Double>?
    private var zoomRange = 0.0...1.0
    private var drag: ChartPreviewInteraction.Drag?
    private var drawn: (key: ChartPlot.Key, plot: ChartPlot)?
    private var small: (plane: ChartPlane, shapes: [ChartShape])?

    init(_ e: Element) {
        cache = ChartDataCache(includeValues: e.kind != .chartLegend)
    }

    static func of(_ e: Element) -> ChartState {
        let state = e.renderObject as? ChartState ?? ChartState(e)
        e.renderObject = state
        state.sync(e)
        return state
    }

    static func neighbour(_ e: Element, _ kind: NodeKind) -> Element? {
        var parent = e.parent
        while let p = parent, p.kind.isTransparent { parent = p.parent }
        func find(_ e: Element) -> Element? { e.kind == kind ? e : e.kind.isTransparent ? e.children.lazy.compactMap(find).first : nil }
        return parent?.children.lazy.compactMap(find).first
    }

    var shownType: ChartType { zoom != nil ? .pie : options.style == .glassFill && type == .line ? .area : type }
    var isZoomed: Bool { options.zoomed || zoom != nil }

    func sync(_ e: Element) {
        let s = e.style
        let data = cache.resolve(x: e.kind == .chartLegend ? .null : s.axisX, series: s.series), type = ChartType.parse(s.chartType), options = ChartOptions.parse(s.chartOptions)
        let changed = data != self.data || type != self.type
        if changed {
            if data.series.map(\.id) != self.data.series.map(\.id) { pickedSeries = nil }
            zoom = nil
            drag = nil
            drawn = nil
            small = nil
        }
        if options.dualAxis != self.options.dualAxis { small = nil }
        if options.zoomed != self.options.zoomed {
            (pickedRange, overview) = options.zoomed ? (nil, pickedRange) : (overview, nil)
        } else if changed || s.chartRange != givenRange {
            pickedRange = nil
        }
        if s.chartVisible != givenSeries { pickedSeries = nil }
        (self.data, self.type, self.options, givenRange, givenSeries) = (data, type, options, s.chartRange, s.chartVisible)
        update()
    }

    private func update() {
        range = zoom != nil ? zoomRange : pickedRange ?? ChartRange.parse(givenRange, minRange: options.minRange)
        mask = ChartVisibility.parse(pickedSeries.map { .list($0.map { .string($0) }) } ?? givenSeries, series: data.series)
    }

    func select(_ range: ClosedRange<Double>) {
        if zoom != nil { zoomRange = range } else { pickedRange = range }
        update()
    }

    func select(_ series: [String]) {
        pickedSeries = series
        update()
    }

    func zoom(_ data: ChartData?, _ range: ClosedRange<Double> = 0...1) {
        zoom = data
        zoomRange = range
        drawn = nil
        small = nil
        update()
    }

    func plot(_ size: CGSize) -> ChartPlot {
        let key = ChartPlot.Key(size: size, range: range, mask: mask, options: options)
        if let drawn, drawn.key == key { return drawn.plot }
        let plot = ChartPlot(self, size)
        drawn = (key, plot)
        return plot
    }

    func previewPlane(_ data: ChartData, _ type: ChartType, _ size: CGSize) -> (plane: ChartPlane, shapes: [ChartShape]) {
        if let small, small.plane.size == size, small.plane.mask == mask { return small }
        let limits = ChartMath.visibleYRange(data: data, type: type, visible: mask, window: 0..<data.count, dualAxis: options.dualAxis)
        let plane = ChartPlane(data, type, size: size, range: 0...1, left: limits.left, right: limits.right, mask: mask, isPreview: true)
        let made = (plane, plane.shapes(ChartShapes()))
        small = made
        return made
    }

    func toggled(_ index: Int, alone: Bool) -> [String]? {
        guard case let .selected(_, ids) = ChartVisibility.legendChange(index: index, solo: alone, series: data.series, mask: mask) else { return nil }
        return ids
    }

    static func preview(_ size: CGSize) -> CGRect { CGRect(x: 16, y: 1, width: max(1, size.width - 32), height: max(1, size.height - 2)) }

    func cursor(at p: CGPoint, in size: CGSize) -> String {
        let area = Self.preview(size)
        guard area.contains(p) else { return "" }
        switch ChartPreviewInteraction.hit(at: p.x, in: area, range: range, paged: zoom != nil || options.paged) {
        case .lowerHandle, .upperHandle: return "resizeHorizontal"
        case .pan, .recenter: return "pointer"
        }
    }

    func press(at p: CGPoint, in size: CGSize, clicks: Int) -> ClosedRange<Double>? {
        drag = nil
        guard let start = ChartPreviewInteraction.begin(at: p.x, in: Self.preview(size), range: range, clicks: clicks, paged: zoom != nil || options.paged, pageCount: zoom?.count) else { return nil }
        drag = start.drag
        return start.range
    }

    func drag(to p: CGPoint, in size: CGSize) -> ClosedRange<Double>? {
        guard let drag else { return nil }
        return ChartPreviewInteraction.continueDrag(drag, to: p.x, in: Self.preview(size), range: range, minRange: options.minRange, pageCount: zoom?.count)
    }
}

extension Typesetter {
    static let chip = Face(family: Palette.system, size: 14, weight: Palette.weight("medium"))

    func chips(_ titles: [String], width: CGFloat) -> (frames: [CGRect], height: CGFloat) {
        ChartLegendLayout.frames(width: width, titles: titles) { line($0, Self.chip, Ink(0, 0, 0)).size.width }
    }

    func measureChart(_ e: Element, width: CGFloat) -> CGSize? {
        if e.kind == .chartLegend { return CGSize(width: width, height: chips(ChartLegendLayout.titles(from: e.style.series), width: width).height) }
        guard e.style.chartOptions != .null else { return nil }
        let options = ChartOptions.parse(e.style.chartOptions)
        guard options.error.isEmpty, options.loading else { return nil }
        return CGSize(width: width, height: ChartLegendLayout.skeletonHeight(width: width, seriesCount: options.skeletonSeries) { line($0, Self.chip, Ink(0, 0, 0)).size.width })
    }
}
