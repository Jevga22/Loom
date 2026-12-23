import Foundation
import LoomGeometry

enum PieChartSectionPlan {
    static let gradientLocations: [CGFloat] = [0.5, 0.65, 0.75, 0.85, 1]
    static let edgeBrightnessFactor: CGFloat = 0.96
    static let fontCacheLimit = 64
    static let labelCacheLimit = 256
    static let tooltipHorizontalPadding: CGFloat = 16
    static let tooltipVerticalPadding: CGFloat = 10
    static let tooltipMaterialOrigin = CGPoint(x: -10, y: -5)
    static let tooltipMaterialExtra = CGSize(width: 20, height: 10)
    static let lineSpacingRatio: CGFloat = 0.12

    struct TooltipMetrics: Equatable {
        let size: CGSize
        let textPosition: CGPoint
        let materialSize: CGSize
        let materialOrigin: CGPoint
    }

    static func darkenedBrightness(_ brightness: CGFloat) -> CGFloat {
        max(0, min(1, brightness * edgeBrightnessFactor))
    }

    static func replicatorAngle(instances: Int) -> CGFloat {
        guard instances > 0 else { return 0 }
        return 2 * .pi / CGFloat(instances)
    }

    static func particleScale(_ imageScale: CGFloat) -> CGFloat {
        max(1, imageScale)
    }

    static func particleSize(pixelWidth: Int, pixelHeight: Int, imageScale: CGFloat) -> CGSize {
        let factor = particleScale(imageScale)
        return CGSize(width: CGFloat(pixelWidth) / factor, height: CGFloat(pixelHeight) / factor)
    }

    static func tooltipMetrics(labelSize: CGSize) -> TooltipMetrics {
        let size = CGSize(
            width: labelSize.width + tooltipHorizontalPadding,
            height: labelSize.height + tooltipVerticalPadding
        )
        let textPosition = CGPoint(
            x: ((size.width - labelSize.width) / 2).rounded(),
            y: ((size.height - labelSize.height) / 2).rounded()
        )
        let materialSize = CGSize(
            width: size.width + tooltipMaterialExtra.width,
            height: size.height + tooltipMaterialExtra.height
        )
        return TooltipMetrics(
            size: size,
            textPosition: textPosition,
            materialSize: materialSize,
            materialOrigin: tooltipMaterialOrigin
        )
    }

    static func totalLimit(for size: CGSize) -> CGFloat {
        min(size.width, size.height) / 2.5
    }

    static func totalFrame(containerSize: CGSize, counterSize: CGSize) -> CGRect {
        CGRect(
            x: ((containerSize.width - counterSize.width) / 2).rounded(),
            y: ((containerSize.height - counterSize.height) / 2).rounded(),
            width: counterSize.width,
            height: counterSize.height
        )
    }

    static func lineSpacing(lineHeight: CGFloat) -> CGFloat {
        floor(lineHeight * lineSpacingRatio)
    }
}
