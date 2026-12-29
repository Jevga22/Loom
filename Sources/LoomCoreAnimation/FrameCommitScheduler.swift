import CLoomBridge
import Foundation

public struct LoomAnimationTimingTrack: Equatable, Sendable {
    public let repeatCount: Double
    public let repeatDuration: Double
    public let autoreverses: Bool
    public let speed: Double
    public let startTime: Double?
    public let duration: Double

    public init(repeatCount: Double, repeatDuration: Double, autoreverses: Bool, speed: Double, startTime: Double?, duration: Double) {
        self.repeatCount = repeatCount
        self.repeatDuration = repeatDuration
        self.autoreverses = autoreverses
        self.speed = speed
        self.startTime = startTime
        self.duration = duration
    }

    package static func end(of tracks: [LoomAnimationTimingTrack], now: Double) -> Double? {
        var end = now
        for track in tracks {
            guard track.repeatCount == 0, track.repeatDuration == 0, !track.autoreverses, track.speed > 0 else { return nil }
            end = max(end, (track.startTime ?? now) + track.duration / track.speed)
        }
        return end
    }
}

public struct LoomFrameCommitScheduler {
    public struct TimedWork {
        public let due: Double
        public let needed: () -> Bool
        public let work: () -> Void

        public init(due: Double, if needed: @escaping () -> Bool = { true }, work: @escaping () -> Void) {
            self.due = due
            self.needed = needed
            self.work = work
        }

        fileprivate func run() { if needed() { work() } }
    }

    public struct EndResult {
        public let releaseRetired: Bool
        public let timedWork: [TimedWork]
        public let shouldScheduleDrain: Bool
    }

    public enum FrameDecision: Equatable {
        case nested
        case topLevel(shouldBracket: Bool)
    }

    private var deliveries: [() -> Void] = []
    private var hostWork: [() -> Void] = []
    private var refreshesShaders = false
    private var frameWork: [() -> Void] = []
    private var timedWork: [TimedWork] = []
    private var queued = 0
    private var schedule = LoomCommitSchedule()
    private var frames = 0
    private var drainScheduled = false
    private var steppedSinceTick = false
    private var depth = 0

    public init() {}

    public var defers: Bool { frames > 0 }
    public var inFrame: Bool { depth > 0 }
    public var hasPending: Bool { queued > 0 }
    public var pendingTimedCount: Int { timedWork.count }

    public func queuesHostWork(isMainThread: Bool) -> Bool {
        isMainThread && ((frames > 0 && depth == 0) || !hostWork.isEmpty)
    }

    public mutating func beginFrames() { frames += 1 }

    public mutating func endFrames() -> EndResult {
        frames -= 1
        let released = frames == 0
        let drain = released && hasPending && !drainScheduled
        if drain { drainScheduled = true }
        let work = released && !timedWork.isEmpty ? releaseTimed() : []
        return EndResult(releaseRetired: released, timedWork: work, shouldScheduleDrain: drain)
    }

    public mutating func finishScheduledDrain() -> Bool {
        drainScheduled = false
        return frames == 0 && hasPending
    }

    public mutating func enqueueDelivery(refreshingShaders: Bool = false, _ action: @escaping () -> Void) -> Bool {
        guard frames > 0 || !deliveries.isEmpty else { return false }
        if refreshingShaders { refreshesShaders = true }
        return Self.append(action, to: &deliveries, count: &queued)
    }

    public mutating func enqueueHostWork(isMainThread: Bool, _ action: @escaping () -> Void) -> Bool {
        guard queuesHostWork(isMainThread: isMainThread) else { return false }
        return Self.append(action, to: &hostWork, count: &queued)
    }

    public mutating func deferWork(_ work: @escaping () -> Void) -> Bool {
        guard frames > 0 else { return false }
        return Self.append(work, to: &frameWork, count: &queued)
    }

    public mutating func scheduleInNextFrame(now: Double, if needed: @escaping () -> Bool = { true }, _ work: @escaping () -> Void) -> Bool {
        guard frames > 0 else { return false }
        timedWork.append(TimedWork(due: now, if: needed, work: work))
        return true
    }

    private mutating func releaseTimed() -> [TimedWork] {
        if schedule.ordered != timedWork.count { return takeTimed(through: nil) { $0 } }
        schedule = LoomCommitSchedule()
        defer { timedWork = [] }
        return timedWork
    }

    private mutating func takeTimed<T>(through now: Double?, _ apply: (TimedWork) -> T) -> [T] {
        var plan = timedWork.indices.map { LoomCommitTime(due: timedWork[$0].due, index: $0) }
        schedule = loom_commit_times(&plan, plan.count, schedule.ordered, now ?? 0, now != nil)
        let due = plan.prefix(schedule.ready).map { apply(timedWork[$0.index]) }
        timedWork = plan.dropFirst(schedule.ready).map { timedWork[$0.index] }
        return due
    }

    public mutating func restore(_ work: [TimedWork]) {
        timedWork = work + releaseTimed()
        schedule = LoomCommitSchedule(ready: 0, ordered: timedWork.count, next: -.infinity)
    }

    public mutating func takeDueWork(now: Double) -> [() -> Void] {
        guard !timedWork.isEmpty else { return [] }
        guard loom_commit_due(schedule, timedWork.count, timedWork[0].due, now) else { return [] }
        if timedWork.count == 1 {
            schedule = LoomCommitSchedule()
            return [timedWork.removeLast().run]
        }
        return takeTimed(through: now) { $0.run }
    }

    public mutating func enterFrame(bracket: Bool = false, drains: Bool = true) -> FrameDecision {
        depth += 1
        guard depth == 1, drains else { return .nested }
        steppedSinceTick = true
        return .topLevel(shouldBracket: bracket || hasPending)
    }

    public mutating func exitFrame() { depth -= 1 }

    public func shouldBracketTick(active: Bool) -> Bool {
        active || (!steppedSinceTick && hasPending)
    }

    public mutating func finishTick() { steppedSinceTick = false }

    private static func append(_ action: @escaping () -> Void, to work: inout [() -> Void], count: inout Int) -> Bool {
        if work.isEmpty { work.reserveCapacity(4) }
        work.append(action)
        count += 1
        return true
    }

    private static func take(_ work: inout [() -> Void], _ count: inout Int) -> [() -> Void] {
        count -= work.count
        defer { work = [] }
        return work
    }

    public mutating func takeFrameWork() -> [() -> Void] { Self.take(&frameWork, &queued) }

    public mutating func takeHostWork() -> [() -> Void] { Self.take(&hostWork, &queued) }

    public mutating func takeDeliveries() -> (deliveries: [() -> Void], refreshesShaders: Bool) {
        defer { refreshesShaders = false }
        return (Self.take(&deliveries, &queued), refreshesShaders)
    }
}
