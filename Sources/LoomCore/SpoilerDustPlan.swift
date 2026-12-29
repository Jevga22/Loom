import CLoomBridge
import Foundation

public enum SpoilerDustPlan {
    public static func specklePixels() -> [UInt8] {
        [255, 73, 254, 230, 254, 230, 255, 73,
         254, 230, 255, 255, 255, 255, 254, 230,
         254, 230, 255, 255, 255, 255, 254, 231,
         255, 74, 254, 231, 255, 228, 255, 74]
    }

    public static let maxBirthRate = 100000.0
    public static let wordDensity = 0.35
    public static let wordInset: CGFloat = 2
    public static let fadeDuration = 0.2

    public static let shimmerInitialLocations: [Double] = [0.0, 0.15, 0.3]
    public static let shimmerFromLocations: [Double] = [-0.6, -0.3, 0.0]
    public static let shimmerToLocations: [Double] = [1.0, 1.3, 1.6]

    public enum FreezeStep: Equatable {
        case pause(speed: Float, timeOffset: Double)
        case resetBeforeResume(pausedOffset: Double, speed: Float, timeOffset: Double, beginTime: Double)
    }

    public static func wordUpdate(for rect: CGRect) -> (wordRect: CGRect, birthRate: Float) {
        let e = loom_dust_emitter(rect.width, rect.height)
        return (CGRect(x: e.rect.x, y: e.rect.y, width: e.rect.width, height: e.rect.height), e.rate)
    }

    public static func attractor(for size: CGSize) -> (radius: CGFloat, falloff: CGFloat) {
        let e = loom_dust_emitter(size.width, size.height)
        return (CGFloat(e.radius), CGFloat(e.falloff))
    }

    public static func mediaBirthRate(size: CGSize, density: Double, cap: Float?, lifetime: Float) -> Double {
        loom_dust_births(size.width, size.height, density, Double(cap ?? .infinity), Double(lifetime))
    }

    public static func twinkle(at age: Double) -> Double { loom_dust_twinkle(age) }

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
