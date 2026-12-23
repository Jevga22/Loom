import Foundation
import LoomGeometry

public struct ChartValueAxes: Equatable {
    public struct Column: Equatable {
        public let ticks: [ChartYTick]
        public let range: ClosedRange<Double>
        public let seriesIndex: Int?
        public let currency: String
        public let isTrailing: Bool
        private let plotRect: CGRect

        init(ticks: [ChartYTick], range: ClosedRange<Double>, seriesIndex: Int?, currency: String, isTrailing: Bool, plotRect: CGRect) {
            self.ticks = ticks
            self.range = range
            self.seriesIndex = seriesIndex
            self.currency = currency
            self.isTrailing = isTrailing
            self.plotRect = plotRect
        }

        public func labelFrame(_ tick: ChartYTick, size: CGSize) -> CGRect? {
            ChartAxisLayout.yTickLabelFrame(value: tick.value, range: range, plotRect: plotRect, labelSize: size, rightAligned: isTrailing)
        }
    }

    public let lines: [CGRect]
    public let line: ChartAxisLine
    public let baseline: CGRect
    public let baselineLine: ChartAxisLine
    public let left: Column
    public let right: Column

    public init(type: ChartType, dualAxis: Bool, seriesCount: Int, leftVisible: Bool, left: ClosedRange<Double>, right: ClosedRange<Double>?,
                leftTicks: [ChartYTick], rightTicks: [ChartYTick], currency: String, plotRect: CGRect, scale: CGFloat) {
        let paint = ChartAxisPaint(type: type, dualAxis: dualAxis, seriesCount: seriesCount)
        let active = ChartAxisLayout.activeGridTicks(leftTicks: leftTicks, leftRange: left, rightTicks: rightTicks, rightRange: right,
                                                     dualAxis: dualAxis, leftVisible: leftVisible)
        let grid = ChartAxisLayout.gridFrames(ticks: active.ticks, range: active.range, plotRect: plotRect, scale: scale)
        lines = grid.lines
        line = paint.grid
        baseline = grid.baseline
        baselineLine = paint.baseline
        self.left = Column(ticks: leftTicks, range: left, seriesIndex: paint.leftSeries, currency: currency, isTrailing: false, plotRect: plotRect)
        self.right = Column(ticks: rightTicks, range: right ?? left, seriesIndex: paint.rightSeries, currency: "", isTrailing: true, plotRect: plotRect)
    }
}
