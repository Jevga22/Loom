import Foundation

public struct LoomSwipeSamples {
    static let window: TimeInterval = 0.1

    private var samples: [(time: TimeInterval, translation: CGFloat)] = []

    public init() {}

    public var translation: CGFloat { samples.last?.translation ?? 0 }

    public var lastInterval: TimeInterval? {
        samples.count >= 2 ? samples[samples.count - 1].time - samples[samples.count - 2].time : nil
    }

    public mutating func add(_ translation: CGFloat, at time: TimeInterval) {
        samples.append((time, translation))
        samples.removeAll { time - $0.time > Self.window }
    }

    public func velocity(at time: TimeInterval) -> CGFloat {
        guard let first = samples.first, let last = samples.last, time - last.time <= Self.window else { return 0 }
        let elapsed = last.time - first.time
        guard elapsed > 0.008 else { return 0 }
        return (last.translation - first.translation) / CGFloat(elapsed)
    }

    public static func report(phase: String, translation: CGFloat, velocity: CGFloat, width: CGFloat, rightToLeft: Bool) -> Value {
        let sign: CGFloat = rightToLeft ? -1 : 1
        let progress = width > 0 ? min(1, max(-1, translation * sign / width)) : 0
        return .record(LoomRecord([
            "phase": .string(phase),
            "progress": .double(Double(progress)),
            "translation": .double(Double(translation * sign)),
            "velocity": .double(Double(velocity * sign)),
        ]))
    }
}
