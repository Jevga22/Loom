import CLoomBridge
import Foundation

public struct LoomKeyframeSegments: Equatable {
    public let keys: [Double]
    private let curves: [Float]
    fileprivate let order: UInt8

    public static func == (a: Self, b: Self) -> Bool { a.keys == b.keys && a.curves == b.curves }

    public init(count: Int, in k: LoomKeyframes, named name: String? = nil) {
        let supplied = k.times(for: count)
        var times = supplied ?? [Double](repeating: 0, count: max(0, count))
        curves = LoomSegmentCurves(k).selected(for: name).flatMap { timing -> [Float] in
            let c = LoomTimingCurve(timing)
            return [Float(c.x1), Float(c.y1), Float(c.x2), Float(c.y2)]
        }
        order = loom_sampling_keys(&times, times.count, supplied != nil, curves, curves.count)
        keys = times
    }

    public func sample(at progress: Double) -> (from: Int, to: Int, fraction: Double)? {
        guard !keys.isEmpty else { return nil }
        let part = sample([], progress)
        return (part.from, part.to, part.fraction)
    }

    fileprivate func sample(_ values: [Double], _ progress: Double) -> LoomSamplingPart {
        loom_sampling_part(keys, keys.count, order != 0, curves, curves.count, values, values.count, progress, nil)
    }

    fileprivate func value(_ values: [Double], _ warp: LoomKeyframeWarp) -> Double {
        var timeline = warp.raw
        return loom_sampling_part(keys, keys.count, order != 0, curves, curves.count, values, values.count, 0, &timeline).value
    }
}

public struct LoomKeyframeTrack {
    public var keys: [Double] { segments.keys }
    public let values: [Double]
    private let segments: LoomKeyframeSegments

    public init(_ values: [Double], in k: LoomKeyframes, named name: String? = nil) {
        self.values = values
        segments = LoomKeyframeSegments(count: values.count, in: k, named: name)
    }

    public init(_ values: [Double], alongside track: LoomKeyframeTrack) {
        self.values = values
        segments = track.segments
    }

    public func value(at progress: Double) -> Double {
        if segments.order == 2, values.count == segments.keys.count { return loom_sampling_linear(values, values.count, progress) }
        return segments.sample(values, progress).value
    }

    public func rest(from progress: Double) -> Double? {
        loom_sampling_rest(keys, keys.count, values, values.count, progress).sampled
    }

    public func value(at warp: LoomKeyframeWarp) -> Double { segments.value(values, warp) }
}

extension LoomKeyframes {
    public func times(for count: Int) -> [Double]? { times?.count == count ? times : nil }

    public func played(_ name: String, maximumBlur: Double = 200) -> [Double]? {
        guard var frames = values[name], !frames.isEmpty else { return nil }
        let property = loom_sampling_property(name, name.utf8.count, frames.count, lists["matrix"]?.count ?? -1)
        guard property != 0 else { return nil }
        if property > 1 { loom_sampling_played(property, &frames, frames.count, maximumBlur) }
        return frames
    }

    public func track(_ name: String, maximumBlur: Double = 200) -> LoomKeyframeTrack? {
        played(name, maximumBlur: maximumBlur).map { LoomKeyframeTrack($0, in: self, named: name) }
    }
}

public struct LoomKeyframeClock {
    private let clock: LoomSamplingClock
    public var duration: Double { clock.duration }

    public init(_ k: LoomKeyframes, start: Double) {
        clock = loom_sampling_clock(start, k.duration, k.offset, k.repeatCount, k.autoreverse, .nan)
    }

    public init(_ k: LoomKeyframes, from now: Double, mediaOffset: Double = 0, on local: (Double) -> Double = { $0 }) {
        let phase = k.globalPhase && k.since == nil ? now + k.delay : .nan
        let start = phase.isFinite ? local(phase) : local(k.since.map { $0 - mediaOffset } ?? now) + k.delay
        clock = loom_sampling_clock(start, k.duration, k.offset, k.repeatCount, k.autoreverse, phase)
    }

    package var end: Double { loom_sampling_end(clock) }
    public func elapsed(at now: Double) -> Double { loom_sampling_elapsed(clock, now) }
    public func progress(at now: Double) -> Double? { loom_sampling_progress(clock, now).sampled }
    public func wait(for progress: Double, at now: Double) -> Double? { loom_sampling_wait(clock, progress, now).sampled }
}

private extension Double {
    var sampled: Double? { isNaN ? nil : self }
}

public struct LoomKeyframeWarp {
    fileprivate let raw: LoomSamplingWarp
    public var progress: Double { raw.progress }

    public init?(_ timeline: LoomKeyframeTimeline, since: Double, duration: Double, at now: Double) {
        let c = LoomTimingCurve(timeline.curve)
        let named: Bool
        switch timeline.curve {
        case .named: named = true
        case .bezier: named = false
        }
        raw = loom_sampling_warp(timeline.from, timeline.to, timeline.duration, c.x1, c.y1, c.x2, c.y2, named, since, duration, now)
        if raw.progress.isNaN { return nil }
    }
}
