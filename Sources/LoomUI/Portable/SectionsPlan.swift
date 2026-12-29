import CLoomBridge
import Foundation
import LoomGeometry

public enum LoomSectionsPlan {
    public static func clampedPageCount(_ count: Int) -> Int { loom_sections_count(count) }
    public static func contentAlpha(isParked: Bool) -> CGFloat { loom_sections_alpha(isParked) }
    public static func shouldPreserveRunningAnimation(isDetached: Bool, hasRunningAnimation: Bool) -> Bool {
        loom_sections_preserve(isDetached, hasRunningAnimation)
    }
    public static func shouldHandleAccessibilityHit(hasWindow: Bool, pageOrderCount: Int) -> Bool {
        loom_sections_accessible(hasWindow, pageOrderCount)
    }
}
