import Foundation

public struct FireTimerGeometry: Equatable {
    public var side: CGFloat
    public var origin: CGPoint
    public var radius: CGFloat

    public init(side: CGFloat, origin: CGPoint, radius: CGFloat) {
        self.side = side
        self.origin = origin
        self.radius = radius
    }

    public var center: CGPoint { CGPoint(x: side / 2, y: side / 2) }

    public func head(_ angle: CGFloat) -> CGPoint {
        CGPoint(x: center.x + cos(angle) * radius, y: center.y + sin(angle) * radius)
    }

    public static func make(_ size: CGSize, lineWidth: CGFloat) -> FireTimerGeometry {
        let diameter = size.width - 8
        let side = diameter + 7
        return FireTimerGeometry(side: side, origin: CGPoint(x: size.width - side, y: ((size.height - side) / 2).rounded()), radius: max(0, (diameter - lineWidth / 2) / 2))
    }
}

public enum FireTimerTiming {
    public static func share(_ remaining: Double, timeout: Double) -> CGFloat {
        max(0, min(0.99, CGFloat(remaining / timeout)))
    }

    public static func angle(_ share: CGFloat) -> CGFloat {
        -.pi / 2 + 2 * .pi * (1 - share)
    }

    public static func longitude(_ angle: CGFloat) -> CGFloat {
        angle - .pi / 2 + .pi / 6
    }
}

public struct FireTimerCountdown: Equatable {
    private var pauseStart: Double?
    private var pausedTotal = 0.0

    public init() {}

    public mutating func retime(paused: Bool, at now: Double) {
        pausedTotal = 0
        pauseStart = paused ? now : nil
    }

    public mutating func setPaused(_ paused: Bool, at now: Double) {
        if paused {
            pauseStart = now
        } else if let start = pauseStart {
            pausedTotal += now - start
            pauseStart = nil
        }
    }

    public func remaining(deadline: Double, timeout: Double, at now: Double) -> Double {
        guard deadline.isFinite else { return timeout }
        let held = pausedTotal + (pauseStart.map { now - $0 } ?? 0)
        return min(timeout, max(0, deadline - now + held))
    }
}

public enum FireTimerPace {
    public static func delay(remaining: Double, timeout: Double, radius: Double, scale: Double, wall: Double, colorCount: Int, perSecondStep: Double) -> Double? {
        guard remaining > 0 else { return nil }
        let pixelsPerSecond = 2 * Double.pi * radius * scale / timeout
        let hold = remaining - 0.99 * timeout
        var delay = hold > 0 ? hold : pixelsPerSecond > 0 ? 0.5 / pixelsPerSecond : remaining
        let steps = perSecondStep * 255
        if colorCount > 1, steps > 0 {
            let perStep = timeout / steps
            delay = min(delay, perStep <= 1 ? wall.rounded(.down) + 1.001 - wall : perStep)
        }
        return max(1.0 / 120, min(delay, remaining))
    }
}

public enum FireTimerWake {
    public static func due(now: Double, deadline: Double, timeout: Double, remaining: Double, hasEvents: Bool, halfSent: Bool, timeoutSent: Bool, paused: Bool) -> Double? {
        guard hasEvents else { return nil }
        var due = Double.infinity
        if !halfSent { due = min(due, deadline - timeout / 2) }
        if !timeoutSent, !paused { due = min(due, now + remaining) }
        return due.isFinite ? due : nil
    }

    public static func events(now: Double, deadline: Double, timeout: Double, remaining: Double, hasEvents: Bool, halfSent: Bool, timeoutSent: Bool, paused: Bool) -> (half: Bool, timeout: Bool) {
        guard hasEvents else { return (false, false) }
        return (!halfSent && now >= deadline - timeout / 2 - 0.001, !timeoutSent && !paused && remaining <= 0.001)
    }
}

public enum FireTimerEvent: String {
    case half, timeout
}

public struct FireTimerState {
    public private(set) var deadline = 0.0
    public private(set) var timeout = 0.0
    public private(set) var paused = false
    private var countdown = FireTimerCountdown()
    private var sent: Set<FireTimerEvent> = []
    private var started = false

    public init() {}

    public mutating func set(deadline: Double, timeout: Double, paused: Bool, restart: Bool = false, at now: Double) -> Bool {
        let retimed = restart || !started || deadline != self.deadline || timeout != self.timeout
        guard retimed || paused != self.paused else { return false }
        if retimed {
            countdown.retime(paused: paused, at: now)
            sent = []
        } else {
            countdown.setPaused(paused, at: now)
        }
        started = true
        (self.deadline, self.timeout, self.paused) = (deadline, timeout, paused)
        return true
    }

    public var timed: Bool { timeout > 0 && deadline > 0 && timeout.isFinite && !deadline.isNaN }
    public var counting: Bool { timed && deadline.isFinite }

    public func remaining(at now: Double) -> Double {
        timed ? countdown.remaining(deadline: deadline, timeout: timeout, at: now) : 0
    }

    public func due(at now: Double, hasEvents: Bool) -> Double? {
        guard counting else { return nil }
        return FireTimerWake.due(now: now, deadline: deadline, timeout: timeout, remaining: remaining(at: now), hasEvents: hasEvents, halfSent: sent.contains(.half), timeoutSent: sent.contains(.timeout), paused: paused)
    }

    public mutating func events(at now: Double, hasEvents: Bool) -> [FireTimerEvent] {
        guard counting else { return [] }
        let due = FireTimerWake.events(now: now, deadline: deadline, timeout: timeout, remaining: remaining(at: now), hasEvents: hasEvents, halfSent: sent.contains(.half), timeoutSent: sent.contains(.timeout), paused: paused)
        let events = (due.half ? [FireTimerEvent.half] : []) + (due.timeout ? [.timeout] : [])
        sent.formUnion(events)
        return events
    }
}

public struct FireTimerBlend {
    public let components: [SIMD4<Double>?]
    public let perSecondStep: Double

    public init(_ components: [SIMD4<Double>?]) {
        self.components = components
        var delta = 0.0
        for (from, to) in zip(components, components.dropFirst()) {
            guard let from, let to else { continue }
            delta = max(delta, abs(from.x - to.x), abs(from.y - to.y), abs(from.z - to.z))
        }
        perSecondStep = delta * Double(max(1, components.count - 1))
    }

    public static func progress(deadline: Double, timeout: Double, wall: Double) -> Double? {
        guard deadline.isFinite, deadline > 0, timeout > 0 else { return nil }
        return 1 - (deadline.rounded(.down) - wall.rounded(.down)) / timeout
    }

    public func at(_ progress: Double) -> (index: Int, color: SIMD4<Double>?) {
        guard components.count > 1 else { return (0, components.first ?? nil) }
        let place = max(0, min(1, progress)) * Double(components.count - 1)
        let index = min(Int(place), components.count - 2)
        guard let from = components[index], let to = components[index + 1] else { return (index, nil) }
        let t = place - Double(index)
        return (index, (1 - t) * from + t * to)
    }
}

public enum FireTimerEmitter {
    public static let rate = 60.0
    public static let lifetime = 0.895
    public static let lifetimeRange = 0.495
    public static let velocity = 6.6
    public static let velocityRange = 0.6
    public static let spread = 140 * Double.pi / 180
    public static let fade = 1.12

    public struct Spark: Equatable {
        public let position: CGPoint
        public let opacity: Double
    }

    public static func diameter(lineWidth: CGFloat) -> CGFloat { lineWidth / 2 + 0.15 }

    public static func sparks(_ geometry: FireTimerGeometry, timeout: Double, remaining: Double) -> [Spark] {
        guard timeout > 0, remaining > 0, remaining <= 0.99 * timeout else { return [] }
        let elapsed = timeout - remaining, oldest = max(0.01 * timeout, elapsed - lifetime - lifetimeRange)
        guard let first = Int(exactly: (oldest * rate).rounded(.up)), let last = Int(exactly: (elapsed * rate).rounded(.down)), first <= last else { return [] }
        return (first...last).compactMap { index in
            let birth = Double(index) / rate, age = elapsed - birth
            var seed = UInt64(index)
            let opacity = 1 - fade * age
            guard age <= lifetime + lifetimeRange * signed(&seed), opacity > 0 else { return nil }
            let angle = FireTimerTiming.angle(FireTimerTiming.share(timeout - birth, timeout: timeout)), head = geometry.head(angle)
            let direction = Double(FireTimerTiming.longitude(angle)) + spread / 2 * signed(&seed), distance = (velocity + velocityRange * signed(&seed)) * age
            return Spark(position: CGPoint(x: Double(head.x) + cos(direction) * distance, y: Double(head.y) + sin(direction) * distance), opacity: opacity)
        }
    }

    private static func signed(_ seed: inout UInt64) -> Double {
        seed &+= 0x9e3779b97f4a7c15
        var z = seed
        z = (z ^ (z >> 30)) &* 0xbf58476d1ce4e5b9
        z = (z ^ (z >> 27)) &* 0x94d049bb133111eb
        return Double((z ^ (z >> 31)) >> 11) / Double(1 << 52) - 1
    }
}
