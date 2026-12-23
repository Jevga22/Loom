import Foundation
import LoomGeometry

public enum LoomSectionsPlan {
    public static func clampedPageCount(_ count: Int) -> Int {
        max(1, count)
    }

    public static func contentAlpha(isParked: Bool) -> CGFloat {
        isParked ? 0 : 1
    }

    public static func shouldPreserveRunningAnimation(isDetached: Bool, hasRunningAnimation: Bool) -> Bool {
        !isDetached && hasRunningAnimation
    }

    public static func shouldHandleAccessibilityHit(hasWindow: Bool, pageOrderCount: Int) -> Bool {
        hasWindow && pageOrderCount > 1
    }
}
