import Foundation
import LoomGeometry

public enum LoomBlurUpdatePlan {
    public static func clampedRadius(requested: CGFloat, limit: CGFloat) -> CGFloat {
        min(limit, max(0, requested))
    }

    public static func shouldUpdate(target: CGFloat, hasFilters: Bool) -> Bool {
        target > 0 || hasFilters
    }

    public static func isUnchanged(hasFilters: Bool, current: CGFloat, target: CGFloat) -> Bool {
        hasFilters && current == target
    }

    public static func shouldRemoveBlur(target: CGFloat, hasKeyframeAnimation: @autoclosure () -> Bool) -> Bool {
        target == 0 && !hasKeyframeAnimation()
    }

    public static func animationStart(hasFilters: Bool, shownRadius: @autoclosure () -> CGFloat) -> CGFloat {
        hasFilters ? shownRadius() : 0
    }
}
