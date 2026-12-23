import Foundation
import LoomGeometry

public enum ChartPreviewLayout {
    private static let sideInset: CGFloat = 16
    private static let verticalInset: CGFloat = 1
    public static let handlePadding: CGFloat = 5

    public static func previewRect(in bounds: CGRect) -> CGRect {
        CGRect(
            x: sideInset,
            y: verticalInset,
            width: max(1, bounds.width - sideInset * 2),
            height: max(1, bounds.height - verticalInset * 2)
        )
    }

    public static func cornerRadius(style: ChartVisualStyle) -> CGFloat {
        style.isGlass ? 9 : 6
    }

    public struct SelectionChrome {
        public let leftTintFrame: CGRect
        public let rightTintFrame: CGRect
        public let frameRect: CGRect
        public let handleSize: CGSize
        public let leftHandleFrame: CGRect
        public let rightHandleFrame: CGRect
    }

    public static func selectionChrome(in pr: CGRect, range: ClosedRange<Double>, style: ChartVisualStyle) -> SelectionChrome {
        let selMin = CGFloat(range.lowerBound) * pr.width
        let selMax = CGFloat(range.upperBound) * pr.width
        let selW = max(0, selMax - selMin)
        let tintInset: CGFloat = 10
        let leftTintFrame = CGRect(x: 0, y: 0, width: selMin + tintInset, height: pr.height)
        let rightTintFrame = CGRect(x: selMax - tintInset, y: 0, width: pr.width - selMax + tintInset, height: pr.height)
        let frameRect = CGRect(x: pr.minX + selMin, y: pr.minY, width: selW, height: pr.height)

        let isGlass = style.isGlass
        let handleWidth: CGFloat = isGlass ? 8 : 2
        let handleHeight: CGFloat = isGlass ? max(0, pr.height - 8) : 16
        let handleY = floor((pr.height - handleHeight) * 0.5)
        let size = CGSize(width: handleWidth, height: handleHeight)
        let padding = Self.handlePadding
        let leftHandleFrame = CGRect(origin: CGPoint(x: 4, y: handleY), size: size).insetBy(dx: -padding, dy: -padding)
        let rightHandleFrame = CGRect(origin: CGPoint(x: selW - 4 - handleWidth, y: handleY), size: size).insetBy(dx: -padding, dy: -padding)
        return SelectionChrome(leftTintFrame: leftTintFrame, rightTintFrame: rightTintFrame, frameRect: frameRect,
                               handleSize: size, leftHandleFrame: leftHandleFrame, rightHandleFrame: rightHandleFrame)
    }

    public static func miniPlotPlan(type: ChartType, isPieZoomed: Bool, seriesCount: Int, visibleMask: [Bool]) -> (type: ChartType, weights: [Double]) {
        let plotType: ChartType = isPieZoomed || type == .bars ? .stackedBars : type == .pie ? .percent : type
        let weights = (0..<seriesCount).map { $0 < visibleMask.count && !visibleMask[$0] ? 0.0 : 1.0 }
        return (plotType, weights)
    }
}

public struct ChartSkeletonLayout: Equatable {
    public let width: Int
    public let height: Int
    public let seriesCount: Int
    public let isDark: Bool
    public let animated: Bool

    public init(size: CGSize, seriesCount: Int, isDark: Bool, animated: Bool) {
        width = Int(size.width.rounded())
        height = Int(size.height.rounded())
        self.seriesCount = seriesCount
        self.isDark = isDark
        self.animated = animated
    }

    public func roundedRects(width: CGFloat, measureTextWidth: (String) -> CGFloat, add: (CGRect, CGFloat) -> Void) {
        let side: CGFloat = 16
        let w = max(40, width - side * 2)
        add(CGRect(x: floor((width - 140) * 0.5), y: 14, width: 140, height: 14), 7)

        let barCount = 16
        let barGap: CGFloat = 6
        let barW = max(4, (w - barGap * CGFloat(barCount - 1)) / CGFloat(barCount))
        let plotTop: CGFloat = 52
        let plotH: CGFloat = 162
        let heights: [CGFloat] = [0.32, 0.52, 0.44, 0.72, 0.61, 0.85, 0.54, 0.68, 0.92, 0.64, 0.48, 0.77, 0.58, 0.83, 0.69, 0.45]
        for i in 0..<barCount {
            let bh = plotH * heights[i % heights.count]
            let bx = side + CGFloat(i) * (barW + barGap)
            let by = plotTop + (plotH - bh)
            add(CGRect(x: bx, y: by, width: barW, height: bh), 4)
        }
        add(CGRect(x: side, y: 251, width: w, height: 46), 9)

        if seriesCount > 1 {
            let titles = [String](repeating: "Series", count: seriesCount)
            let layout = ChartLegendLayout.frames(width: width, titles: titles, measureTextWidth: measureTextWidth)
            for f in layout.frames {
                let shifted = f.offsetBy(dx: 0, dy: ChartLegendLayout.baseCardContentHeight)
                add(shifted, 15)
            }
        }
    }
}

public struct ChartHeaderLayout {
    public static let height: CGFloat = 40
    public static let buttonHeight: CGFloat = 26
    public let options: ChartOptions

    public init(options: ChartOptions) {
        self.options = options
    }

    public func title(data: ChartData, range: ClosedRange<Double>, type: ChartType, pieDay: @autoclosure () -> Double?) -> String {
        if !options.title.isEmpty { return options.title }
        if let day = pieDay() { return ChartMath.formatDayTitle(day) }
        return ChartMath.formatRangeTitle(x: data.x, range: range, xFormat: options.xFormat,
                                          stepInterval: data.stepInterval, type: type, dualAxis: options.dualAxis)
    }

    public static func titleFrame(width: CGFloat, size: CGSize) -> CGRect {
        let x = floor((width - size.width) * 0.5)
        let y = floor((height - size.height) * 0.5) - 1
        return CGRect(origin: CGPoint(x: x, y: y), size: size)
    }

    public var zoomLabel: String { "‹ " + options.strings.zoomOut }
    public var glass: Bool { options.style.isGlass }
    public var borderWidth: CGFloat { glass ? 1 : 0 }

    public static func zoomFrames(size: CGSize) -> (button: CGRect, label: CGRect) {
        let pad: CGFloat = 10
        let button = CGRect(x: 12, y: floor((height - buttonHeight) * 0.5), width: size.width + pad * 2, height: buttonHeight)
        let label = CGRect(origin: CGPoint(x: pad, y: floor((buttonHeight - size.height) * 0.5)), size: size)
        return (button, label)
    }
}

public struct ChartHoverState {
    public static let sideInset: CGFloat = 16
    public let normalizedX: Double
    public let redrawsBars: Bool

    public static func plotRect(in bounds: CGRect, header: Bool) -> CGRect {
        let top: CGFloat = header ? ChartHeaderLayout.height : 12
        return CGRect(x: sideInset, y: top, width: max(1, bounds.width - sideInset * 2),
                      height: max(1, bounds.height - top - 35))
    }

    public static func canHover(options: ChartOptions, data: ChartData) -> Bool {
        !options.loading && options.error.isEmpty && !data.isEmpty
    }

    public static func cartesian(at point: CGPoint, plotRect pr: CGRect, type: ChartType) -> ChartHoverState? {
        guard pr.insetBy(dx: -8, dy: 0).contains(point) else { return nil }
        let normX = pr.width > 0 ? Double((point.x - pr.minX) / pr.width) : 0
        return ChartHoverState(normalizedX: normX, redrawsBars: type == .bars || type == .stackedBars)
    }

    public func index(data: ChartData, range: ClosedRange<Double>, stepMidpointOffset: Bool, leadingInterval: Double) -> Int? {
        ChartMath.hitTestCartesian(x: data.x, range: range, normalizedX: normalizedX, stepInterval: data.stepInterval,
                                   stepMidpointOffset: stepMidpointOffset, leadingInterval: leadingInterval)?.index
    }
}
