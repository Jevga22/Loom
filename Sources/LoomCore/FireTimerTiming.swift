import CLoomBridge
import Foundation

private extension Double {
    var fireTime: Double? { isNaN ? nil : self }
}

public struct FireTimerGeometry: Equatable {
    public var side: CGFloat
    public var origin: CGPoint
    public var radius: CGFloat
    public var center: CGPoint { CGPoint(x: side / 2, y: side / 2) }
    fileprivate var raw: LoomFireGeometry { .init(side: side, origin: .init(x: origin.x, y: origin.y), radius: radius) }

    public func head(_ angle: CGFloat) -> CGPoint {
        let p = loom_fire_head(raw, angle)
        return CGPoint(x: p.x, y: p.y)
    }

    public static func make(_ size: CGSize, lineWidth: CGFloat) -> FireTimerGeometry {
        let g = loom_fire_geometry(size.width, size.height, lineWidth)
        return FireTimerGeometry(side: g.side, origin: CGPoint(x: g.origin.x, y: g.origin.y), radius: g.radius)
    }
}

public enum FireTimerTiming {
    public static func share(_ remaining: Double, timeout: Double) -> CGFloat { loom_fire_share(remaining, timeout) }
    public static func angle(_ share: CGFloat) -> CGFloat { loom_fire_angle(share) }
    public static func longitude(_ angle: CGFloat) -> CGFloat { loom_fire_longitude(angle) }
}

public typealias FireTimerCountdown = LoomFireCountdown

extension LoomFireCountdown: @retroactive Equatable {
    public static func == (a: Self, b: Self) -> Bool { (a.start, a.paused, a.total) == (b.start, b.paused, b.total) }
    public mutating func retime(paused: Bool, at now: Double) { self = loom_fire_pause(self, paused, now, true) }
    public mutating func setPaused(_ paused: Bool, at now: Double) { self = loom_fire_pause(self, paused, now, false) }
    public func remaining(deadline: Double, timeout: Double, at now: Double) -> Double { loom_fire_remaining(self, deadline, timeout, now) }
}

public enum FireTimerPace {
    public static func delay(remaining: Double, timeout: Double, radius: Double, scale: Double, wall: Double, colorCount: Int, perSecondStep: Double) -> Double? {
        loom_fire_delay(remaining, timeout, radius, scale, wall, colorCount, perSecondStep).fireTime
    }
}

public enum FireTimerWake {
    public static func due(now: Double, deadline: Double, timeout: Double, remaining: Double, hasEvents: Bool, halfSent: Bool, timeoutSent: Bool, paused: Bool) -> Double? {
        loom_fire_due(now, deadline, timeout, remaining, hasEvents, halfSent, timeoutSent, paused).fireTime
    }

    public static func events(now: Double, deadline: Double, timeout: Double, remaining: Double, hasEvents: Bool, halfSent: Bool, timeoutSent: Bool, paused: Bool) -> (half: Bool, timeout: Bool) {
        let events = loom_fire_events(now, deadline, timeout, remaining, hasEvents, halfSent, timeoutSent, paused)
        return (events.half, events.timeout)
    }
}

public enum FireTimerEvent: String { case half, timeout }

public struct FireTimerState {
    private var clock = LoomFireClock()
    public var deadline: Double { clock.deadline }
    public var timeout: Double { clock.timeout }
    public var paused: Bool { clock.paused }
    public var timed: Bool { loom_fire_read(clock, 0, false).timed }
    public var counting: Bool { loom_fire_read(clock, 0, false).counting }

    public init() {}

    public mutating func set(deadline: Double, timeout: Double, paused: Bool, restart: Bool = false, at now: Double) -> Bool {
        let change = loom_fire_set(clock, deadline, timeout, paused, restart, now)
        clock = change.clock
        return change.changed
    }

    public func remaining(at now: Double) -> Double { loom_fire_read(clock, now, false).remaining }
    public func due(at now: Double, hasEvents: Bool) -> Double? { loom_fire_read(clock, now, hasEvents).due.fireTime }

    public mutating func events(at now: Double, hasEvents: Bool) -> [FireTimerEvent] {
        let delivery = loom_fire_send(clock, now, hasEvents)
        clock = delivery.clock
        return (delivery.sent.half ? [.half] : []) + (delivery.sent.timeout ? [.timeout] : [])
    }
}

public struct FireTimerBlend {
    private let stops: [LoomFireStop]
    public let components: [SIMD4<Double>?]
    public let perSecondStep: Double
    public let redrawStep: Double

    public init(_ components: [SIMD4<Double>?]) {
        self.components = components
        stops = components.map { $0.map { LoomFireStop(r: $0.x, g: $0.y, b: $0.z, a: $0.w, present: 1) } ?? .init() }
        let steps = loom_fire_steps(stops, stops.count)
        (perSecondStep, redrawStep) = (steps.x, steps.y)
    }

    public static func progress(deadline: Double, timeout: Double, wall: Double) -> Double? { loom_fire_progress(deadline, timeout, wall).fireTime }

    public func at(_ progress: Double) -> (index: Int, color: SIMD4<Double>?) {
        let match = loom_fire_color(stops, stops.count, progress), c = match.color
        return (match.index, c.present == 0 ? nil : SIMD4(c.r, c.g, c.b, c.a))
    }
}

extension LoomFireSpark: @retroactive Equatable {
    public var position: CGPoint { CGPoint(x: x, y: y) }
    public static func == (a: Self, b: Self) -> Bool { (a.x, a.y, a.opacity) == (b.x, b.y, b.opacity) }
}

public enum FireTimerEmitter {
    public typealias Spark = LoomFireSpark
    public static func diameter(lineWidth: CGFloat) -> CGFloat { loom_fire_diameter(lineWidth) }

    public static func sparks(_ geometry: FireTimerGeometry, timeout: Double, remaining: Double) -> [Spark] {
        var output = [Spark](repeating: .init(), count: 96)
        var n = loom_fire_sparks(geometry.raw, timeout, remaining, &output, output.count)
        if n > output.count {
            output = [Spark](repeating: .init(), count: n)
            n = loom_fire_sparks(geometry.raw, timeout, remaining, &output, output.count)
        }
        output.removeLast(output.count - n)
        return output
    }
}
