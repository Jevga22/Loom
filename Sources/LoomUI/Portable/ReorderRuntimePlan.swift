import Foundation
import LoomGeometry

public enum LoomReorderRuntimePlan {
    public static let dropDuration = 0.25
    public static let cornersDuration = 0.18
    public static let slideDuration = 0.25
    public static let stripSlideDuration = 0.2

    public static func shouldStartLift(isDragging: Bool, isLanding: Bool) -> Bool {
        !isDragging && !isLanding
    }
}
