import Foundation

public enum LoomInactivePausePolicy {
    public static func repeatsForever(repeatCount: Float, repeatDuration: Double) -> Bool {
        repeatCount == .infinity || repeatDuration == .infinity || repeatCount >= 1_000
    }

    public static func isStalledAnimation(repeatsForever: Bool, isRemovedOnCompletion: Bool, key: String) -> Bool {
        !repeatsForever && (isRemovedOnCompletion || key.hasPrefix("appear") || key.hasPrefix("retire"))
    }

    public enum Visit: Equatable {
        case descend
        case skip
        case pause
    }

    public static func visit(hasAnimations: Bool, speed: @autoclosure () -> Float,
                             alreadyPaused: @autoclosure () -> Bool,
                             repeatsForever: @autoclosure () -> Bool) -> Visit {
        guard hasAnimations else { return .descend }
        if speed() == 0 { return alreadyPaused() ? .skip : .descend }
        return repeatsForever() ? .pause : .descend
    }

    public static func restoredSpeed(_ stored: Float?) -> Float {
        let speed = stored ?? 1
        return speed == 0 ? 1 : speed
    }

    public static func resumedBeginTime(now: Double, pausedOffset: Double, speed: Float) -> Double {
        now - pausedOffset / Double(speed)
    }

    public static func nextMark(after current: UInt32) -> UInt32 {
        let next = current &+ 1
        return next == 0 ? 1 : next
    }
}
