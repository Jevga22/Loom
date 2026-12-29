import CLoomBridge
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
        self.interval = loom_frames_interval(maxFps)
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
        loom_frames_model_time(hostTime(), frameTime)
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

    private var active: [LoomFrameLink] {
        entries.compactMap { entry in entry.link.flatMap { $0.isActive ? $0 : nil } }
    }

    private var screenRate: Double {
        Double(LoomPlatformScreens.current.map { LoomFrameClock.benchRate ?? $0.frameRate } ?? 60)
    }

    static func ticks(every interval: Double, at rate: Double) -> Double {
        loom_frames_ticks(interval, rate)
    }

    static func rate(for intervals: [Double], screenRate top: Double) -> Double {
        loom_frames_rate(intervals, intervals.count, top)
    }

    func refresh() {
        if delivering {
            needsRefresh = true
            return
        }
        entries.removeAll { $0.link?.isValid != true }
        let active = self.active
        guard isForeground, !active.isEmpty else {
            stop()
            return
        }
        start(rate: LoomScreenFrames.rate(for: active.map { $0.interval }, screenRate: screenRate))
    }

    private func start(rate: Double) {
        observe()
        let screen = LoomPlatformScreens.current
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
            let created = DispatchSource.makeTimerSource(queue: .main)
            created.setEventHandler { [weak self] in self?.timerStep() }
            created.resume()
            timer = created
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

    private func observe() {
        guard stopObserving == nil else { return }
        stopObserving = LoomPlatformScreens.observe { [weak self] in self?.refresh() }
    }

    func deliver(timestamp: Double, target: Double, refresh: Double) {
        let interval = target - timestamp
        let period = refresh > 0 ? refresh : interval
        if period > 0 {
            var grid = frameGrid ?? MetalGlassSegmentedLens.FrameGrid(origin: target, period: period)
            frameGrid = nil
            grid.noteFrame(target: target, timestamp: timestamp, period: period)
            frameGrid = grid
        }
        deliver(now: target, period: LoomFrameClockPolicy.clampedFramePeriod(interval))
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
        let due = active.filter { loom_frames_due($0.last, $0.interval, now, givesPassedTime) }
        let batched = due.count > 1
        if batched { LoomLayerTransaction.begin() }
        for link in due where link.isActive {
            let duration = loom_frames_duration(link.last, link.interval, now, vsyncPeriod, period, givesPassedTime)
            link.last = now
            link.tick(duration)
        }
        if batched { LoomLayerTransaction.commit() }
        delivering = false
        let lost = entries.contains { $0.link?.isValid != true }
        if needsRefresh || lost {
            needsRefresh = false
            refresh()
        }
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

    deinit {
        link?.invalidate()
    }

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
