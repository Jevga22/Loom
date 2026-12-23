import Foundation
import LoomGeometry

public enum LoomNativeControlsPlan {
    public static func clampedVerticalFade(top: Double, bottom: Double) -> (start: Double, end: Double) {
        let start = max(0, min(1, top))
        let end = max(start, min(1, bottom))
        return (start, end)
    }

    public static func shouldClipCorners(radius: CGFloat) -> Bool {
        radius > 0
    }

    public static func shouldAnimateMask(duration: Double?) -> Bool {
        guard let duration else { return false }
        return duration > 0
    }
}
