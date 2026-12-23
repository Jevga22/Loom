import Foundation
import LoomCore

struct LoomShaderClock {
    let speed: Double
    let boost: Double
    let boostCurve: LoomCurve?
    let key: Value
    let name: String?
    let anchor: Anchor?

    struct Anchor: Equatable {
        let since: Double
        let from: Double
        let to: Double?
        let curve: LoomCurve?

        init?(_ r: LoomRecord) {
            guard let since = r["since"]?.asDouble, since.isFinite, since > 0 else { return nil }
            self.since = since
            let from = r["from"]?.asDouble ?? 0
            self.from = from.isFinite ? from : 0
            let to = r["to"]?.asDouble
            let duration = r["duration"]?.asDouble ?? 0
            if let to, to.isFinite, duration.isFinite, duration > 0 {
                self.to = to
                curve = LoomCurve.timed(LoomTiming.parse(r["curve"]) ?? .named("linear"), duration: min(duration, 3600), delay: 0)
            } else {
                self.to = nil
                curve = nil
            }
        }

        func time(at now: Double) -> Double {
            let elapsed = max(0, now - since)
            guard let to, let curve else { return from + elapsed }
            guard elapsed < curve.duration else { return to + (elapsed - curve.duration) }
            return from + (to - from) * curve.progress(at: elapsed)
        }
    }

    init?(_ value: Value) {
        guard case let .record(r) = value else { return nil }
        let speed = r["speed"]?.asDouble ?? 1
        guard speed.isFinite else { return nil }
        self.speed = max(-100, min(100, speed))
        let boost = r["boost"]?.asDouble ?? 0
        self.boost = boost.isFinite ? max(-100, min(100, boost)) : 0
        let duration = r["boostDuration"]?.asDouble ?? 0
        let curveName = r["boostCurve"]?.asString ?? "easeInOut"
        boostCurve = duration.isFinite && duration > 0 ? LoomCurve(kind: .timing(curveName), duration: min(duration, 60), delay: 0) : nil
        key = r["key"] ?? .null
        name = r["name"]?.asString.flatMap { $0.isEmpty ? nil : $0 }
        anchor = Anchor(r)
    }

    func rate(sinceKick elapsed: Double?) -> Double {
        guard let elapsed, let boostCurve, boost != 0, elapsed < boostCurve.duration else { return speed }
        return speed * (1 + boost * (1 - boostCurve.progress(at: max(0, elapsed))))
    }
}

final class LoomShaderClockState {
    private final class Weak {
        weak var state: LoomShaderClockState?
        init(_ state: LoomShaderClockState) { self.state = state }
    }

    private static var shared: [String: Weak] = [:]

    private(set) var spec: LoomShaderClock
    private var phase = 0.0
    private var last: Double?
    private var kickAt: Double?
    private var key: Value
    var name: String? { spec.name }

    private init(_ spec: LoomShaderClock) {
        self.spec = spec
        key = spec.key
    }

    static func make(_ spec: LoomShaderClock, view: AnyObject?, now: Double) -> LoomShaderClockState {
        guard let name = spec.name, let view else { return LoomShaderClockState(spec) }
        let id = "\(ObjectIdentifier(view).hashValue):\(name)"
        if let existing = shared[id]?.state {
            existing.set(spec, now: now)
            return existing
        }
        if shared.count > 64 { shared = shared.filter { $0.value.state != nil } }
        let made = LoomShaderClockState(spec)
        shared[id] = Weak(made)
        return made
    }

    func set(_ next: LoomShaderClock, now: Double) {
        if next.key != key {
            _ = advance(to: now)
            kickAt = now
        }
        key = next.key
        spec = next
    }

    func advance(to now: Double) -> Double {
        defer { last = max(last ?? now, now) }
        guard let last else { return phase }
        let dt = min(0.1, now - last)
        guard dt > 0 else { return phase }
        phase += dt * spec.rate(sinceKick: kickAt.map { now - dt / 2 - $0 })
        return phase
    }
}
