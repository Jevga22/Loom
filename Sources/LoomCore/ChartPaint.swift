import Foundation
import LoomGeometry

public struct ChartSeriesPaint: Equatable {
    public static let lineWidth: CGFloat = 2
    public static let fillAlpha = 0.28

    public let isMitered: Bool
    public let opacity: Double
    public let fillOpacity: Double?

    public init(type: ChartType, weight: Double, highlighting: Bool) {
        isMitered = type == .step
        opacity = highlighting ? 0.5 : (type.startsAtZero ? 1 : weight)
        fillOpacity = type == .area ? weight : nil
    }

    public static func previewLineWidth(_ type: ChartType) -> CGFloat { type == .step ? 2 : 1 }
}

public enum ChartAxisLine {
    case grid
    case barGrid
    case baseline
}

public struct ChartAxisPaint: Equatable {
    public let grid: ChartAxisLine
    public let baseline: ChartAxisLine
    public let leftSeries: Int?
    public let rightSeries: Int?

    public init(type: ChartType, dualAxis: Bool, seriesCount: Int) {
        let usesBarGrid = ChartAxisLayout.usesBarGrid(type: type, dualAxis: dualAxis)
        grid = usesBarGrid ? .barGrid : .grid
        baseline = usesBarGrid ? .barGrid : .baseline
        leftSeries = dualAxis && seriesCount > 0 ? 0 : nil
        rightSeries = dualAxis && seriesCount > 1 ? 1 : nil
    }
}

extension ChartColors {
    public subscript(line: ChartAxisLine) -> ChartTint {
        switch line {
        case .grid: return gridLine
        case .barGrid: return barGridLine
        case .baseline: return baseLine
        }
    }
}

public struct ChartAxisLabelLayout: Equatable {
    public let size: CGSize
    public let textX: CGFloat
    public let iconOrigin: CGPoint

    public init(textSize: CGSize, hasIcon: Bool) {
        let lead: CGFloat = hasIcon ? 11 : 0
        size = CGSize(width: ceil(textSize.width + lead + 2), height: ceil(textSize.height + 2))
        textX = lead + 0.5
        iconOrigin = CGPoint(x: 0.5, y: (size.height - 8) * 0.5)
    }
}
