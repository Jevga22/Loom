import Foundation
import LoomCore

struct ChartTooltipTarget: Equatable {
    let index: Int
    let pieSum: Double
    let anchorX: CGFloat

    init?(slice: Int?, in slices: [ChartPieSlice], plotRect: CGRect) {
        guard let slice, slices.indices.contains(slice) else { return nil }
        index = slices[slice].seriesIndex
        pieSum = slices[slice].sum
        anchorX = plotRect.width / 4
    }

    init(_ overlay: ChartPlotOverlay, plotRect: CGRect) {
        index = overlay.hoveredIndex
        pieSum = 0
        anchorX = plotRect.minX + overlay.x
    }

    func frame(size: CGSize, plotRect: CGRect, containerWidth: CGFloat, scale: CGFloat) -> CGRect {
        let x = ChartTooltipLayout.originX(anchor: anchorX, width: size.width, containerWidth: containerWidth)
        return CGRect(x: floor(x * scale) / scale, y: plotRect.minY + 5, width: size.width, height: size.height)
    }
}
