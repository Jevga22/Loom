import Foundation

public enum LoomSlideMotion {
    public static let mass: Double = 3
    public static let stiffness: Double = 1000
    public static let damping: Double = 500
    public static let springDuration: Double = 0.5
    public static let stripDuration: Double = 0.35

    public static func curve(over duration: Double) -> LoomCurve {
        LoomCurve(kind: .spring(mass: mass, stiffness: stiffness, damping: damping, springDuration: springDuration), duration: duration, delay: 0)
    }

    public static func duration(ofPages pages: Bool) -> Double {
        pages ? LoomPagingState.settleDuration : stripDuration
    }
}
