import Foundation

public enum SpoilerDustPlan {
    public static func specklePixels() -> [UInt8] {
        [255, 73, 254, 230, 254, 230, 255, 73,
         254, 230, 255, 255, 255, 255, 254, 230,
         254, 230, 255, 255, 255, 255, 254, 231,
         255, 74, 254, 231, 255, 228, 255, 74]
    }

    public static let wordDensity = 0.35
    public static let fadeDuration = 0.2

    public enum FreezeStep: Equatable {
        case pause(speed: Float, timeOffset: Double)
        case resetBeforeResume(pausedOffset: Double, speed: Float, timeOffset: Double, beginTime: Double)
    }

    public static func wordUpdate(for rect: CGRect) -> (wordRect: CGRect, birthRate: Float) {
        let w = rect.width - 4, h = rect.height - 4
        if w < 0 || h < 0 { return (.zero, 0) }
        return (CGRect(x: 2, y: 2, width: w, height: h), Float(Double.minimum(100_000, w * h * wordDensity)))
    }

    public static func attractor(for size: CGSize) -> (radius: CGFloat, falloff: CGFloat) {
        let radius = CGFloat.maximum(size.width, size.height)
        return (radius, radius * -0.5)
    }

    public static func freezeStep(
        frozen: Bool,
        currentlyFrozen: Bool,
        currentLocalTime: @autoclosure () -> Double,
        currentOffset: Double
    ) -> FreezeStep? {
        guard frozen != currentlyFrozen else { return nil }
        if frozen {
            return .pause(speed: 0, timeOffset: currentLocalTime())
        }
        return .resetBeforeResume(pausedOffset: currentOffset, speed: 1, timeOffset: 0, beginTime: 0)
    }

    public static func resumedBeginTime(localTimeAfterReset: Double, pausedOffset: Double) -> Double {
        localTimeAfterReset - pausedOffset
    }
}
