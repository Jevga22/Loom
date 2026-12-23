import Foundation

public struct LoomKeyframeTrack {
    public let keys: [Double]
    public let values: [Double]
    let curves: [LoomKeyframeCurve?]

    public init(_ values: [Double], in k: LoomKeyframes, named name: String? = nil) {
        self.values = values
        keys = k.times.flatMap { $0.count == values.count ? $0 : nil } ?? values.indices.map { Double($0) / Double(max(1, values.count - 1)) }
        curves = LoomSegmentCurves(k).selected(for: name).map(LoomKeyframeCurve.init)
    }

    public init(_ values: [Double], alongside track: LoomKeyframeTrack) {
        self.values = values
        keys = track.keys
        curves = track.curves
    }

    public func value(at progress: Double) -> Double {
        value(at: progress, shown: progress) { $0 }
    }

    public func value(at warp: LoomKeyframeWarp) -> Double {
        value(at: warp.progress, shown: warp.shown, key: warp.map)
    }

    private func value(at progress: Double, shown: Double, key: (Double) -> Double) -> Double {
        guard progress >= keys[0] else { return values[0] }
        guard progress < keys[keys.count - 1] else { return values[values.count - 1] }
        var index = 0
        while index < keys.count - 2, progress >= keys[index + 1] { index += 1 }
        let start = key(keys[index]), end = key(keys[index + 1])
        var fraction = end > start ? (shown - start) / (end - start) : 1
        if let curve = curves[min(index, curves.count - 1)] { fraction = curve.value(at: fraction) }
        return values[index] + (values[index + 1] - values[index]) * fraction
    }
}

public struct LoomKeyframeClock {
    private let start: Double
    public let duration: Double
    private let offset: Double
    private let cycle: Double
    private let total: Double

    public init(_ k: LoomKeyframes, start: Double) {
        self.start = start
        duration = max(0.001, k.duration)
        offset = k.offset
        cycle = duration * (k.autoreverse ? 2 : 1)
        total = k.repeatCount == .infinity ? .infinity : cycle * Double(max(1, k.repeatCount))
    }

    public func elapsed(at now: Double) -> Double { now - start + offset }

    public func progress(at now: Double) -> Double? {
        let elapsed = elapsed(at: now)
        if elapsed >= total { return nil }
        if elapsed <= 0 { return 0 }
        let phase = elapsed.truncatingRemainder(dividingBy: cycle) / duration
        return phase > 1 ? 2 - phase : phase
    }
}

public struct LoomKeyframeWarp {
    public let progress: Double
    let shown: Double
    private let timeline: LoomKeyframeTimeline
    private let duration: Double

    public init?(_ timeline: LoomKeyframeTimeline, since: Double, duration: Double, at now: Double) {
        let shown = (now - since) / timeline.duration
        if shown >= 1 { return nil }
        self.shown = max(0, shown)
        self.timeline = timeline
        self.duration = duration
        progress = shown < 0 ? -.infinity : (timeline.from + (timeline.to - timeline.from) * LoomKeyframeWarp.forward(timeline.curve, shown)) / duration
    }

    func map(_ key: Double) -> Double {
        let span = timeline.to - timeline.from
        return LoomKeyframeWarp.inverse(timeline.curve, min(1, max(0, (key * duration - timeline.from) / span)))
    }

    private static func controls(_ timing: LoomTiming) -> (Double, Double, Double, Double)? {
        switch timing {
        case let .bezier(a, b, c, d): return (a, b, c, d)
        case .named: return LoomKeyframeCurve(timing).map { ($0.x1, $0.y1, $0.x2, $0.y2) }
        }
    }

    private static func smoothstep(_ p: (Double, Double, Double, Double)) -> Bool {
        abs(p.0 - 1.0 / 3) < 1e-5 && abs(p.1) < 1e-9 && abs(p.2 - 2.0 / 3) < 1e-5 && abs(p.3 - 1) < 1e-9
    }

    private static func cubic(_ a: Double, _ b: Double, _ s: Double) -> Double {
        3 * (1 - s) * (1 - s) * s * a + 3 * (1 - s) * s * s * b + s * s * s
    }

    private static func solve(_ target: Double, _ a: Double, _ b: Double) -> Double {
        var lo = 0.0, hi = 1.0
        for _ in 0 ..< 52 {
            let mid = (lo + hi) / 2
            if cubic(a, b, mid) < target { lo = mid } else { hi = mid }
        }
        return (lo + hi) / 2
    }

    private static func forward(_ timing: LoomTiming, _ x: Double) -> Double {
        let x = min(1, max(0, x))
        guard let p = controls(timing) else { return x }
        if smoothstep(p) { return x * x * (3 - 2 * x) }
        return cubic(p.1, p.3, solve(x, p.0, p.2))
    }

    private static func inverse(_ timing: LoomTiming, _ y: Double) -> Double {
        if y <= 0 { return 0 }
        if y >= 1 { return 1 }
        guard let p = controls(timing) else { return y }
        if smoothstep(p) {
            let k = 1 - 2 * y
            return 0.5 - sin(atan2(k, (max(0, 1 - k * k)).squareRoot()) / 3)
        }
        return cubic(p.0, p.2, solve(y, p.1, p.3))
    }
}

struct LoomKeyframeCurve {
    let x1: Double, y1: Double, x2: Double, y2: Double

    init?(_ timing: LoomTiming) {
        func single(_ v: Double) -> Double { Double(Float(v)) }
        let c = LoomTimingCurve(timing)
        (x1, y1, x2, y2) = (single(c.x1), single(c.y1), single(c.x2), single(c.y2))
        if (x1, y1, x2, y2) == (0, 0, 1, 1) { return nil }
    }

    func value(at x: Double) -> Double { LoomCurve.bezier(x1, y1, x2, y2, x) }
}
