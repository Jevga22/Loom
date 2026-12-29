import Foundation
import LoomGeometry

public enum LoomModalViewPlan {
    public static let defaultCornerRadius: CGFloat = 20
    public static let shadowBlurRadius: CGFloat = 20
    public static let shadowAlpha: CGFloat = 0.3

    public static func borderWidth(scale: CGFloat) -> CGFloat {
        1 / scale
    }
}
