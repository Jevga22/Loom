import Foundation
import LoomGeometry

public enum LoomBakedGlassPlan {
    public static let cacheLimit = 64
    public static let shadowOffset = CGSize(width: 0, height: -2)
    public static let shadowBlur: CGFloat = 10

    public static func isBakedLook(_ look: String?) -> Bool {
        look == "baked"
    }

    public static func resolvedDark(appearance: String?, themeIsDark: Bool) -> Bool {
        switch appearance {
        case "dark": return true
        case "light": return false
        default: return themeIsDark
        }
    }

    public static func shadowAlpha(dark: Bool) -> CGFloat {
        dark ? 0.32 : 0.13
    }

    public static func borderAlphas(dark: Bool) -> (top: CGFloat, bottom: CGFloat, rim: CGFloat) {
        dark ? (0.22, 0.06, 0.08) : (0.9, 0.35, 0.05)
    }

    public static func shouldClearCache(count: Int) -> Bool {
        count >= cacheLimit
    }

    public static func paddedFrame(size: CGSize, pad: CGFloat) -> CGRect {
        CGRect(origin: .zero, size: size).insetBy(dx: -pad, dy: -pad)
    }
}
