import Foundation
import LoomCore
import LoomGeometry

enum LoomChartPreviewLayerPlan {
    static let clipCornerRadius: CGFloat = 9
    static let frameBorderWidth: CGFloat = 1.5

    static func canLayout(size: CGSize) -> Bool {
        size.width.isFinite && size.height.isFinite && size.width > 0 && size.height > 0
    }

    static func canRender(size: CGSize) -> Bool {
        size.width.isFinite && size.height.isFinite && size.width > 1 && size.height > 1
    }
}

struct LoomChartPreviewChromePlan: Equatable {
    let cornerRadius: CGFloat
    let tintAlpha: CGFloat?

    init(style: ChartVisualStyle) {
        cornerRadius = ChartPreviewLayout.cornerRadius(style: style)
        tintAlpha = style.isGlass ? ChartPreviewChrome.glassTintAlpha : nil
    }

    func tint<Color>(_ color: Color, faded: (Color, CGFloat) -> Color?) -> Color? {
        guard let tintAlpha else { return color }
        return faded(color, tintAlpha)
    }
}
