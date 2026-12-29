import Foundation
import LoomCore
import LoomCoreAnimation

public final class LoomFrameLink {
    fileprivate weak var frames: LoomScreenFrames?
    fileprivate let interval: Double
    fileprivate let tick: (Double) -> Void
    fileprivate var last: Double = 0
    fileprivate var isValid = true

    public var isPaused: Bool {
        didSet {
            guard isPaused != oldValue else { return }
            last = 0
            frames?.refresh()
        }
    }

    fileprivate init(frames: LoomScreenFrames, maxFps: Double, paused: Bool, tick: @escaping (Double) -> Void) {
        self.frames = frames
        self.interval = maxFps.isFinite && maxFps > 0 ? 1 / maxFps : 0
        self.isPaused = paused
        self.tick = tick
    }

    fileprivate var isActive: Bool { isValid && !isPaused }

    public func invalidate() {
        guard isValid else { return }
        isValid = false
        frames?.refresh()
    }
}

public final class LoomScreenFrames {
    public static let shared = LoomScreenFrames()

    private final class Entry {
        weak var link: LoomFrameLink?
        init(_ link: LoomFrameLink) { self.link = link }
    }

    private var entries: [Entry] = []
    private var link: LoomDisplayLink?
    private weak var linkScreen: LoomFrameScreen?
    private var timer: DispatchSourceTimer?
    private var timerRate: Double = 0
    private var stopObserving: (() -> Void)?
    private var delivering = false
    private var needsRefresh = false
    public private(set) var deliveredFrames = 0
    public private(set) var frameTime: Double = 0
    private(set) var frameGrid: MetalGlassSegmentedLens.FrameGrid?
    public var vsyncPeriod: Double { frameGrid?.period ?? 0 }
    var givesPassedTime = LoomPlatformScreens.givesPassedTime
    var hostTime: () -> Double = { LoomHostClock.now }

    var modelTime: Double {
        let host = hostTime()
        return frameTime > 0 && abs(host - frameTime) < 0.25 ? frameTime : host
    }

    public var isForeground = true {
        didSet { if isForeground != oldValue { refresh() } }
    }

    public var isRunning: Bool { link != nil || timer != nil }

    public func link(maxFps: Double = 60, paused: Bool = false, _ tick: @escaping (Double) -> Void) -> LoomFrameLink {
        let link = LoomFrameLink(frames: self, maxFps: maxFps, paused: paused, tick: tick)
        entries.append(Entry(link))
        refresh()
        return link
    }

    static func ticks(every interval: Double, at rate: Double) -> Double {
        rate / max(1, (rate * interval * 0.9 - 1e-9).rounded(.up))
    }

    static func rate(for intervals: [Double], screenRate top: Double) -> Double {
        guard top.isFinite, top > 0 else { return 60 }
        guard intervals.allSatisfy({ $0.isFinite && $0 > 0 }) else { return top }
        let wanted = intervals.map { ticks(every: $0, at: top) }
        guard let fastest = wanted.max(), fastest > 0 else { return top }
        let limit = Int(min(4096, (top / fastest).rounded(.up)))
        for divisor in stride(from: limit, to: 1, by: -1) {
            let rate = top / Double(divisor)
            if zip(intervals, wanted).allSatisfy({ ticks(every: $0, at: rate) >= $1 - 1e-9 }) { return rate }
        }
        return top
    }

    func refresh() {
        needsRefresh = delivering
        guard !delivering else { return }
        entries.removeAll { $0.link?.isValid != true }
        let intervals = entries.compactMap { $0.link.flatMap { $0.isActive ? $0.interval : nil } }
        guard isForeground, !intervals.isEmpty else { return stop() }
        if stopObserving == nil { stopObserving = LoomPlatformScreens.observe { [weak self] in self?.refresh() } }
        let screen = LoomPlatformScreens.current
        let screenRate = Double(screen.map { LoomFrameClock.benchRate ?? $0.frameRate } ?? 60)
        let rate = Self.rate(for: intervals, screenRate: screenRate)
        if link == nil || linkScreen !== screen {
            link?.invalidate()
            link = screen?.makeDisplayLink { [weak self] in self?.deliver(timestamp: $0.timestamp, target: $0.target, refresh: $0.duration) }
            linkScreen = screen
        }
        if let link {
            timer?.cancel()
            timer = nil
            link.setRate(rate >= screenRate ? nil : .steady(Float(rate)))
            return
        }
        if timer == nil {
            timer = DispatchSource.makeTimerSource(queue: .main)
            timer?.setEventHandler { [weak self] in self?.timerStep() }
            timer?.resume()
            timerRate = 0
        }
        if rate != timerRate, let timer {
            timerRate = rate
            timer.schedule(deadline: .now() + 1 / rate, repeating: 1 / rate, leeway: .milliseconds(2))
        }
    }

    private func stop() {
        link?.invalidate()
        link = nil
        linkScreen = nil
        timer?.cancel()
        timer = nil
        timerRate = 0
        stopObserving?()
        stopObserving = nil
    }

    func deliver(timestamp: Double, target: Double, refresh: Double) {
        let interval = target - timestamp
        let period = refresh > 0 ? refresh : interval
        if period > 0 {
            if frameGrid == nil { frameGrid = MetalGlassSegmentedLens.FrameGrid(origin: target, period: period) }
            frameGrid?.noteFrame(target: target, timestamp: timestamp, period: period)
        }
        deliver(now: target, period: min(max(interval, 1.0 / 480), 0.1))
    }

    func timerStep() {
        frameGrid = nil
        deliver(now: hostTime(), period: timerRate > 0 ? 1 / timerRate : 1.0 / 60)
    }

    func deliver(now time: Double, period: Double) {
        let now = givesPassedTime ? max(time, frameTime) : time
        deliveredFrames += 1
        frameTime = now
        delivering = true
        let due = entries.compactMap { entry -> LoomFrameLink? in
            guard let link = entry.link, link.isActive else { return nil }
            guard link.last > 0 else { return link }
            guard !givesPassedTime || now > link.last, link.interval <= 0 || now - link.last >= link.interval * 0.9 else { return nil }
            return link
        }
        let batched = due.count > 1
        if batched { LoomLayerTransaction.begin() }
        for link in due where link.isActive {
            let first = link.interval > 0 ? link.interval : givesPassedTime && vsyncPeriod > 0 ? vsyncPeriod : period
            let duration = givesPassedTime && link.last > 0 ? min(now - link.last, link.interval + 0.1) : first
            link.last = now
            link.tick(duration)
        }
        if batched { LoomLayerTransaction.commit() }
        delivering = false
        if needsRefresh || entries.contains(where: { $0.link?.isValid != true }) { refresh() }
    }
}

extension LoomScreenFrames: LoomFrameDriver {
    public func loomFrames(maxFps: Double, _ tick: @escaping (Double) -> Void) -> () -> Void {
        let link = self.link(maxFps: maxFps, tick)
        return { link.invalidate() }
    }
}

public final class LoomTween {
    private var link: LoomFrameLink?
    private let curve: LoomCurve
    private let from: CGFloat
    private let to: CGFloat
    private let start: Double
    private let now: () -> Double
    private let update: (CGFloat) -> Void
    private let completion: () -> Void

    public init(duration: Double, from: CGFloat, to: CGFloat, curve: LoomCurve.Kind = .timing("easeOut"), frames: LoomScreenFrames = .shared, now: @escaping () -> Double = { LoomHostClock.now }, update: @escaping (CGFloat) -> Void, completion: @escaping () -> Void = {}) {
        self.curve = LoomCurve(kind: curve, duration: max(0, duration), delay: 0)
        self.from = from
        self.to = to
        self.now = now
        self.start = now()
        self.update = update
        self.completion = completion
        update(from)
        self.link = frames.link(maxFps: 0) { [weak self] _ in self?.step() }
    }

    deinit { link?.invalidate() }

    public var isRunning: Bool { link != nil }

    public func invalidate() {
        link?.invalidate()
        link = nil
    }

    private func step() {
        guard link != nil else { return }
        let elapsed = now() - start
        let progress = CGFloat(curve.progress(at: elapsed))
        update(from + (to - from) * progress)
        guard elapsed >= curve.duration else { return }
        invalidate()
        completion()
    }
}
