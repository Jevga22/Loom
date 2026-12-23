import Foundation
import LoomGeometry

public enum LoomFireTimerSparksPlan {
    public static func opacity(at time: Double, birth: Double, lifetime: Double) -> CGFloat {
        let remaining = max(0, 1 - (time - birth) / lifetime)
        return CGFloat(remaining * remaining)
    }

    public static func shouldDraw(atStartupClamp: Bool, wasAtStartupClamp: Bool, isBlank: Bool) -> Bool {
        !atStartupClamp || !wasAtStartupClamp || isBlank
    }

    public static func particleOrigin(position: CGFloat, radius: CGFloat) -> CGFloat {
        position - radius
    }
}
