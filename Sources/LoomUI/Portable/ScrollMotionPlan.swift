import Foundation
import LoomGeometry

enum LoomScrollMotionPlan {
    static let defaultDuration: Double = 0.35
    static let defaultScreenRate: Int = 60

    static func shouldCancelActiveNavigation(animated: Bool, duration: Double, hasActiveNavigation: @autoclosure () -> Bool) -> Bool {
        (!animated || duration <= 0) && hasActiveNavigation()
    }

    static func shouldInstallFlight(displacement: CGFloat, remaining: Double) -> Bool {
        displacement != 0 && remaining > 0
    }

    static func resolvedVisibleOffsetY(scrollOffsetY: CGFloat, hasActiveNavigation: Bool, residualOffsetY: @autoclosure () -> CGFloat) -> CGFloat {
        guard hasActiveNavigation else { return scrollOffsetY }
        return scrollOffsetY + residualOffsetY()
    }

    static func resolvedScreenRate(_ rate: Int?) -> Int {
        rate ?? defaultScreenRate
    }
}
