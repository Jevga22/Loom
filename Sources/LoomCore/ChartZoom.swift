import Foundation
import LoomGeometry

public struct ChartPieZoom: Equatable {
    public let data: ChartData
    public var range: ClosedRange<Double>

    public init(data: ChartData, range: ClosedRange<Double>) {
        self.data = data
        self.range = range
    }

    public init(around index: Int, in source: ChartData) {
        let window = ChartMath.pieZoomWindow(around: index, count: source.count)
        data = ChartData(x: Array(source.x[window]), series: source.series.map { series in
            ChartSeries(id: series.id, name: series.name, color: series.color, darkColor: series.darkColor, values: Array(series.values[window]))
        })
        range = ChartMath.pagedRange(index: index - window.lowerBound, count: data.count)
    }

    public var selectedIndex: Int { ChartMath.pagedIndex(center: (range.lowerBound + range.upperBound) / 2, count: data.count) }
}

public enum ChartClick: Equatable {
    case none
    case closePie
    case zoomOut
    case openPie(ChartPieZoom)
    case zoom(x: Double, index: Int)

    public static func onZoomOutButton(at point: CGPoint, button: CGRect, options: ChartOptions, showsPie: Bool) -> ChartClick {
        guard options.zoomed || showsPie, button.insetBy(dx: -6, dy: -6).contains(point) else { return .none }
        return showsPie ? .closePie : .zoomOut
    }

    public static func onPlot(index: Int?, data: ChartData, type: ChartType, options: ChartOptions) -> ChartClick {
        guard type != .pie, let index, index < data.count else { return .none }
        if type == .percent && options.zoomToPie { return .openPie(ChartPieZoom(around: index, in: data)) }
        guard options.zoomable && !options.zoomed else { return .none }
        return .zoom(x: data.x[index], index: index)
    }
}
