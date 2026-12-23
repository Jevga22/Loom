import Foundation
import LoomCore

struct ChartPreviewHandleKey<Space: Equatable>: Equatable {
    let size: CGSize
    let style: ChartVisualStyle
    let themeIdentity: Int
    let scale: CGFloat
    let space: Space
}

struct ChartPreviewHandlePlan {
    let scale: CGFloat
    let pixelWidth: Int
    let pixelHeight: Int
    let canvasFrame: CGRect
    let shapeFrame: CGRect
    let usesPaletteFill: Bool
    let appearance: ChartPreviewChrome.HandleAppearance

    init?<Space: Equatable>(replacing key: inout ChartPreviewHandleKey<Space>?, size: CGSize, style: ChartVisualStyle,
                            themeIdentity: Int, isDark: Bool, contentsScale: CGFloat, space: Space) {
        let scale = max(1, contentsScale)
        let next = ChartPreviewHandleKey(size: size, style: style, themeIdentity: themeIdentity, scale: scale, space: space)
        guard key != next else { return nil }
        key = next

        let padding = ChartPreviewLayout.handlePadding
        let bitmapSize = ChartPreviewChrome.handleBitmapSize(handleSize: size, padding: padding, scale: scale)
        self.scale = scale
        pixelWidth = bitmapSize.pixelWidth
        pixelHeight = bitmapSize.pixelHeight
        canvasFrame = CGRect(x: 0, y: 0, width: bitmapSize.logicalWidth, height: bitmapSize.logicalHeight)
        shapeFrame = CGRect(origin: CGPoint(x: padding, y: padding), size: size)
        usesPaletteFill = style.isGlass
        appearance = ChartPreviewChrome.handleAppearance(isGlass: style.isGlass, isDark: isDark)
    }
}
