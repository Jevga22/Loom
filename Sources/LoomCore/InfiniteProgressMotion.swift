import Foundation
import CLoomBridge

public struct InfiniteProgressRing: Equatable {
    public let center: CGPoint
    public let radius: CGFloat
    public let lineWidth: CGFloat

    public init(size: CGSize, style: InfiniteProgressMotion.Style) {
        let ring = loom_infinite_size(size.width, Double(style.lineWidth ?? .nan), style.inset)
        center = CGPoint(x: size.width / 2, y: size.height / 2)
        (radius, lineWidth) = (ring.radius, ring.width)
    }
}

public struct InfiniteProgressTrack: Equatable {
    public enum Property: String { case strokeStart, strokeEnd, rotation = "transform.rotation.z" }
    public enum Rest { case none, before, after }

    public let property: Property
    public let from: CGFloat
    public let to: CGFloat
    public private(set) var begin = 0.0
    public let duration: Double
    public private(set) var rest = Rest.none

    private static let timing = loom_infinite_timings()
    public static let turn = Self(property: .rotation, from: timing.from, to: timing.to, duration: timing.period)
    public static let grow = Self(property: .strokeEnd, from: 0, to: 1, duration: timing.growth, rest: .after)
    public static let shrink = Self(property: .strokeStart, from: 0, to: 1, begin: grow.duration, duration: timing.growth, rest: .before)
    public static let cycle = shrink.begin + shrink.duration
}

public struct InfiniteProgressArc: Equatable {
    public let start: CGFloat
    public let end: CGFloat
    public let turn: CGFloat
}

public struct InfiniteProgressMotion {
    public struct Style: Equatable {
        public private(set) var progress: CGFloat?
        public private(set) var lineWidth: CGFloat?
        public private(set) var inset: CGFloat = 0

        public init() {}

        public init(progress: Double?, lineWidth: CGFloat?, inset: CGFloat) {
            self.progress = progress.map { CGFloat(max(0, min(1, $0))) }
            self.lineWidth = lineWidth
            self.inset = inset
        }
    }

    public typealias Sweep = LoomInfiniteSweep

    public enum Change: Equatable { case none, started, updated }

    public private(set) var style = Style()
    public private(set) var isStarted = false
    public var sweep: Sweep? { state.sweep.duration > 0 ? state.sweep : nil }
    private var state = LoomInfiniteState(turning: .nan, cycling: .nan, sweep: .init())

    public init() {}

    public mutating func apply(_ next: Style) -> Change {
        guard !isStarted || next != style else { return .none }
        defer { isStarted = true }
        style = next
        return isStarted ? .updated : .started
    }

    public mutating func sweep(at time: Double, moving: Bool) -> Sweep? {
        state = loom_infinite_move(state, time, Double(style.progress ?? .nan), moving)
        return sweep
    }

    public mutating func land() { state = loom_infinite_land(state) }

    package func sample(at time: Double) -> LoomInfiniteArc { loom_infinite_arc(state, time) }

    public func arc(at time: Double) -> InfiniteProgressArc {
        let arc = sample(at: time)
        return InfiniteProgressArc(start: arc.start, end: arc.end, turn: arc.turn)
    }

    public func moves(at time: Double) -> Bool { sweep == nil ? isStarted : sample(at: time).wait >= 0 }
}

extension LoomInfiniteSweep: @retroactive Equatable {
    public static func == (a: Self, b: Self) -> Bool { (a.from, a.to, a.begin, a.duration) == (b.from, b.to, b.begin, b.duration) }
    public func value(at time: Double) -> CGFloat { loom_infinite_value(self, time) }
}
