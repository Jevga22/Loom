import Foundation
import LoomGeometry

enum LoomVariableBlurPlan {
    static func pixelDimensions(maskHeight: CGFloat, scale: CGFloat) -> (width: Int, height: Int) {
        (max(1, Int(scale.rounded(.up))), max(1, Int((maskHeight * scale).rounded(.up))))
    }

    static func backdropScale(captureDensity: CGFloat, scale: CGFloat) -> CGFloat {
        min(1, captureDensity / max(1, scale))
    }

    static func clampedEdgeSize(requested: CGFloat, height: CGFloat) -> CGFloat {
        min(height, max(1, requested))
    }

    static func clampedRadius(requested: CGFloat, limit: CGFloat) -> CGFloat {
        max(0, min(limit, requested))
    }

    static func isVariableBlur(material: String?) -> Bool {
        material == "variableBlur"
    }

    static func isTopFade(fade: String?) -> Bool {
        fade == "top"
    }

    static func shouldAnimateBounds(hasCurve: Bool, currentSize: CGSize) -> Bool {
        hasCurve && currentSize != .zero
    }
}
