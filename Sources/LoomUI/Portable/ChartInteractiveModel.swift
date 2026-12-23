import Foundation
import LoomCore

struct PieZoomState {
    let data: ChartData
    var range: ClosedRange<Double>

    var selectedIndex: Int { ChartMath.pagedIndex(center: (range.lowerBound + range.upperBound) / 2, count: data.count) }
}

struct TooltipKey: Equatable {
    let index: Int
    let pieSum: Double
    let type: ChartType
    let zoomable: Bool
    let zoomed: Bool
    let currency: String
    let rate: Double
    let visibleMask: [Bool]
    let themeIdentity: Int
    let scale: CGFloat
}

struct ChartInteractiveModel {
    let changedData: Bool
    let reveal: Bool
    let animate: Bool

    static func animates(_ options: ChartOptions, rendered: Bool, reduceMotion: @autoclosure () -> Bool) -> Bool {
        rendered && options.animated && !reduceMotion()
    }

    init(data: ChartData, type: ChartType, options: ChartOptions, nextData: ChartData, nextType: ChartType,
         nextOptions: ChartOptions, rendered: Bool, reduceMotion: @autoclosure () -> Bool, overrideIDs: inout [String]?) {
        changedData = nextData != data || nextType != type
        reveal = options.loading && !nextOptions.loading && nextOptions.error.isEmpty
        animate = Self.animates(nextOptions, rendered: rendered, reduceMotion: reduceMotion())
        if changedData && nextData.series.map(\.id) != data.series.map(\.id) {
            overrideIDs = nil
        }
    }

    func configureMotion(_ motion: inout ChartMotion, previous: ClosedRange<Double>, target: ClosedRange<Double>, pie: Bool) {
        if animate && !changedData && !pie && previous != target {
            motion.startRange(from: previous)
        } else if changedData || !animate {
            motion.clearRange()
        }
    }

    static func updateRange(_ value: Value, configured: inout Value, previous: ClosedRange<Double>, selection: inout ChartRangeSelection,
                            options: ChartOptions, pie: Bool) -> Bool {
        guard value != configured else { return false }
        configured = value
        selection.configure(ChartRange.parse(value, minRange: options.minRange), zoomed: options.zoomed, changedData: false)
        return !pie && previous != selection.range
    }

    struct RangeChange {
        let clearHover: Bool
        let dragPlot: Bool
        let animate: Bool
    }

    static func applyInteractiveRange(_ range: ClosedRange<Double>, target: ClosedRange<Double>, motion: inout ChartMotion,
                                      pieZoom: inout PieZoomState?, selection: inout ChartRangeSelection, dragging: Bool,
                                      type: ChartType, rendered: Bool, options: ChartOptions, reduceMotion: @autoclosure () -> Bool) -> RangeChange? {
        guard range != target || motion.range != nil else { return nil }
        motion.clearRange()
        if pieZoom != nil {
            pieZoom?.range = range
        } else {
            selection.select(range)
        }
        let dragPlot = dragging && type != .pie && rendered && !options.loading && options.error.isEmpty
        return RangeChange(clearHover: pieZoom != nil, dragPlot: dragPlot, animate: !dragPlot && animates(options, rendered: rendered, reduceMotion: reduceMotion()))
    }

    static func applyInteractiveVisible(_ ids: [String], overrideIDs: inout [String]?, series: [ChartSeries]) -> [Bool] {
        overrideIDs = ids
        return visibility(.null, overrideIDs: ids, series: series)
    }

    static func visibility(_ value: Value, overrideIDs: [String]?, series: [ChartSeries]) -> [Bool] {
        if let overrideIDs, value == .null {
            return ChartVisibility.parse(.list(overrideIDs.map { .string($0) }), series: series)
        }
        return ChartVisibility.parse(value, series: series)
    }
}

enum ChartSiblings {
    static func find<C, P, L>(from element: Element, chartLayer: (Element) -> C?, previewLayer: (Element) -> P?,
                              legendLayer: (Element) -> L?) -> (chart: C?, preview: P?, legend: L?) {
        guard let parent = element.layoutParent else { return (nil, nil, nil) }
        var chart: C?
        var preview: P?
        var legend: L?
        func visit(_ node: Element) {
            if node.kind.isTransparent {
                for c in node.children { visit(c) }
                return
            }
            switch node.kind {
            case .chart: if chart == nil { chart = chartLayer(node) }
            case .chartPreview: if preview == nil { preview = previewLayer(node) }
            case .chartLegend: if legend == nil { legend = legendLayer(node) }
            default: break
            }
        }
        for c in parent.children { visit(c) }
        return (chart, preview, legend)
    }
}
