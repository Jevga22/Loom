import CLoomBridge
import Foundation

public struct LoomFrameRatePreference: Equatable, Sendable {
    public let minimum: Float
    public let maximum: Float
    public let preferred: Float

    public init(minimum: Float, maximum: Float, preferred: Float) {
        self.minimum = minimum
        self.maximum = maximum
        self.preferred = preferred
    }

    public static func steady(_ rate: Float) -> LoomFrameRatePreference {
        LoomFrameRatePreference(minimum: rate, maximum: rate, preferred: rate)
    }

    public static func fast(screenRate: Float, lowPower: Bool) -> LoomFrameRatePreference? {
        loom_clock_schedule(screenRate, screenRate, screenRate, true, 0, false, 1, true, [], 0, lowPower, false).choice.preference
    }
}

extension LoomRateChoice {
    package var preference: LoomFrameRatePreference? {
        valid ? LoomFrameRatePreference(minimum: minimum, maximum: maximum, preferred: preferred) : nil
    }
}

public final class LoomFrameClockRegistry {
    private var state = LoomClockSubscription()
    private var ticks: [(Double) -> Void] = []

    public init() {}

    deinit { if state.handle != 0 { loom_bridge_free(state.handle) } }

    public var count: Int { state.count }
    public var isEmpty: Bool { count == 0 }
    public var wantsFast: Bool { state.fast }
    package var shortestInterval: Double { state.interval }

    public func nextTick(after now: Double) -> Double? {
        guard !isEmpty else { return nil }
        let next = loom_clock_time(state.handle, now, false, false, false)
        return next.valid ? next.time : nil
    }

    public func add(maxFps: Double, fast: Bool = false, initialTimestamp: Double? = nil, untrusted: Bool = false, tick: @escaping (Double) -> Void) -> Int {
        state = loom_clock_subscription(state.handle, true, 0, maxFps, fast, initialTimestamp != nil, initialTimestamp ?? 0, untrusted)
        ticks.append(tick)
        return state.id
    }

    public func remove(_ id: Int) {
        guard !isEmpty else { return }
        state = loom_clock_subscription(state.handle, false, id, 0, false, false, 0, false)
        if state.changed { ticks.remove(at: state.index) }
    }

    public func resetLastTimestamps(to timestamp: Double?) {
        if !isEmpty { _ = loom_clock_time(state.handle, timestamp ?? 0, true, timestamp != nil, false) }
    }

    public func pause(for seconds: Double) {
        if !isEmpty { _ = loom_clock_time(state.handle, seconds, false, false, true) }
    }

    public func deliver(at now: Double, ordered: Bool, bracket: ((Bool, () -> Void) -> Void)? = nil, onSubscriberTick: ((Int, Bool, () -> Void) -> Void)? = nil, afterTicks: (() -> Void)? = nil) {
        let snapshot = ticks
        let body = {
            var start = 0
            while start < snapshot.count {
                let step = loom_clock_due(self.state.handle, now, start, bracket != nil)
                guard step.due else { break }
                let tick = snapshot[step.index]
                if let onSubscriberTick { onSubscriberTick(step.id, step.fast) { tick(step.dt) } }
                else { tick(step.dt) }
                start = step.index + 1
            }
            afterTicks?()
        }
        guard let bracket else { return body() }
        if !snapshot.isEmpty { loom_clock_bracket(state.handle, true) }
        bracket(snapshot.count > 1, body)
        if !snapshot.isEmpty { loom_clock_bracket(state.handle, false) }
    }
}
