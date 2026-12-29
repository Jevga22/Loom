import CLoomBridge
import Foundation

public struct LoomMenuMotion: Equatable {
    public var show: Double?, hide: Double?

    package let reveal: LoomMenuReveal

    public init(show: Double?, hide: Double?, reveal: Value? = nil) {
        func duration(_ seconds: Double) -> Double { loom_menu_time(seconds) }
        (self.show, self.hide) = (show.map(duration), hide.map(duration))
        self.reveal = LoomMenuReveal(reveal)
    }
}

extension LoomBubbleFrame: @retroactive Equatable {
    public static func == (lhs: Self, rhs: Self) -> Bool {
        (lhs.fraction, lhs.scale, lhs.opacity, lhs.radius) == (rhs.fraction, rhs.scale, rhs.opacity, rhs.radius)
    }
}

public struct LoomMenuBubble {
    public typealias Frame = LoomBubbleFrame

    public static let appearScale: CGFloat = 0.42, fadeDuration = 0.2
    package static let fadeStart = 0.1

    package let frames: [Frame], morphsCorner: Bool

    package init(fromScale: CGFloat, restingRadius: CGFloat, size: CGSize) {
        let pill = loom_bubble_pill(restingRadius, size.width, size.height)
        morphsCorner = pill > restingRadius
        let steps = Double(Self.openness.count - 1)
        frames = Self.openness.enumerated().map { loom_bubble_key($1, Double($0) / steps, fromScale, pill, restingRadius) }
    }

    public static func frame(at time: Double, fromScale: CGFloat = appearScale, restingRadius: CGFloat, size: CGSize) -> Frame? {
        let key = loom_bubble_frame(time, fromScale, restingRadius, size.width, size.height)
        return key.fraction < 0 ? nil : key
    }

    public static func fadeOpacity(at time: Double) -> Double? {
        let alpha = loom_bubble_fade(time)
        return alpha < 0 ? nil : alpha
    }

    public static func pose(opened: Double?, closed: Double?, at time: Double, still: Bool, restingRadius: CGFloat, size: CGSize) -> (scale: Double, opacity: Double, radius: Double, isMoving: Bool)? {
        let pose = loom_menu_pose(opened ?? .nan, closed ?? .nan, time, still, restingRadius, size.width, size.height)
        return pose.fraction < 0 ? nil : (pose.scale, pose.opacity, pose.radius, pose.fraction > 0)
    }

    package static let duration = loom_bubble_duration()

    package static let openness: [Double] = {
        let count = loom_menu_frames(duration, 0)
        return (0 ..< count).map { loom_bubble_open($0, count) }
    }()

    package static func opacity(_ openness: CGFloat) -> CGFloat {
        loom_bubble_opacity(openness)
    }
}

package struct LoomMenuReveal: Equatable {
    private let samples: [Double]
    package let band: Double

    package init(_ reveal: Value?) {
        if case let .record(plan)? = reveal, case let .list(frames)? = plan["frames"], let height = plan["band"]?.asFiniteDouble {
            let values = frames.flatMap { frame -> [Double] in
                guard case let .list(row) = frame, row.count == 4 else { return [] }
                return row.compactMap(\.asFiniteDouble)
            }
            if values.count == frames.count * 4, loom_menu_reveal_valid(values, values.count, height) {
                (samples, band) = (values, height)
                return
            }
        }
        (samples, band) = ([], 0)
    }

    package struct Plan {
        package let fractions: [Double], rects: [CGRect], opacities: [Double]
        package let fade: (starts: [CGPoint], ends: [CGPoint])?
    }

    package func plan(anchor: CGPoint, shape: CGRect, duration: Double) -> Plan? {
        guard duration > 0, shape.width > 0, shape.height > 0 else { return nil }
        let corner = loom_menu_direction(anchor.x, anchor.y, .init(shape))
        let leading = corner & 1 != 0, upper = corner & 2 != 0
        let count = frameCount(duration: duration)
        let frames = (0 ..< count).map { frame(at: $0, count: count, shape: shape, leading: leading, upper: upper) }
        let fades = band > 0 ? (0 ..< count).map { fade(at: $0, upper: upper) } : []
        return Plan(fractions: frames.map { $0.fraction }, rects: frames.map { $0.rect }, opacities: frames.map { $0.opacity },
                    fade: fades.isEmpty ? nil : (fades.map { $0.start }, fades.map { $0.end }))
    }

    package func frameCount(duration: Double) -> Int {
        loom_menu_frames(duration, samples.count / 4)
    }

    package func frame(at index: Int, count: Int, shape: CGRect, leading: Bool, upper: Bool) -> (fraction: Double, rect: CGRect, opacity: Double) {
        let i = index * 4
        let sample = samples.isEmpty ? LoomControlRect() : LoomControlRect(x: samples[i], y: samples[i + 1], width: samples[i + 2], height: samples[i + 3])
        let frame = loom_menu_reveal(index, count, .init(shape), leading, upper, !samples.isEmpty, sample)
        return (frame.fraction, frame.rect.tokenRect, frame.opacity)
    }

    package func fade(at index: Int, upper: Bool) -> (start: CGPoint, end: CGPoint) {
        let f = loom_menu_fade(samples[index * 4 + 3], upper, band)
        return (CGPoint(x: f.x, y: f.y), CGPoint(x: f.width, y: f.height))
    }

    package static func unfold(_ fraction: Double, within share: Double) -> Double {
        loom_menu_unfold(fraction, share)
    }
}
