import CLoomBridge
import Foundation

public enum LoomVariableBlurMask {
    public enum Fade: Equatable {
        case bottom
        case top
    }

    public static let captureDensity: CGFloat = 1.5

    public static func maskHeight(for height: CGFloat) -> CGFloat {
        max(1, min(2048, height))
    }

    public struct GradientStop: Equatable {
        public let location: CGFloat
        public let alpha: CGFloat
    }

    public static let gradientStops: [GradientStop] = {
        var n = [Double](repeating: 0, count: 180)
        _ = loom_blur_stops(&n, n.count)
        return stride(from: 0, to: n.count, by: 2).map { GradientStop(location: n[$0], alpha: n[$0 + 1]) }
    }()

    public struct Layout: Equatable {
        public let gradientFrame: CGRect
        public let solidFrame: CGRect
        public let gradientStart: CGPoint
        public let gradientEnd: CGPoint
    }

    public static func layout(size: CGSize, height: CGFloat, edgeSize: CGFloat, fade: Fade) -> Layout {
        let h = min(size.height, max(0, edgeSize * (size.height / max(1, height)))), inverted = fade == .top
        let gradientFrame = CGRect(x: 0, y: inverted ? 0 : size.height - h, width: size.width, height: h)
        let solidFrame = CGRect(x: 0, y: inverted ? h : 0, width: size.width, height: size.height - h)
        return Layout(gradientFrame: gradientFrame, solidFrame: solidFrame,
                      gradientStart: CGPoint(x: 0, y: inverted ? gradientFrame.maxY : gradientFrame.minY),
                      gradientEnd: CGPoint(x: 0, y: inverted ? gradientFrame.minY : gradientFrame.maxY))
    }
}
