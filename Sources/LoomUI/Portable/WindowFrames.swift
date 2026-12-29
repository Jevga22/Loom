#if LOOM_PORTABLE
import CLoomBridge
import Foundation
import LoomCore
import LoomCoreAnimation

public final class LoomWindowFrames: LoomFrameScreen {
    public static var current: () -> LoomWindowFrames? = { nil }
    public static var driving: (LoomHostWindow?) -> LoomWindowFrames? = { _ in nil }
    private static let patience = loom_window_patience()
    private static let soon = 0.02

    private final class Link: LoomDisplayLink {
        let frames: LoomWindowFrames
        let step: (LoomFrameTick) -> Void
        var rate: LoomFrameRatePreference?
        var last = -Double.infinity
        var target: Double
        var isValid = true

        init(_ frames: LoomWindowFrames, target: Double, _ step: @escaping (LoomFrameTick) -> Void) { (self.frames, self.target, self.step) = (frames, target, step) }
        deinit { frames.settle() }

        func setRate(_ rate: LoomFrameRatePreference?) {
            guard rate != self.rate else { return }
            self.rate = rate
            frames.settle()
        }

        func invalidate() {
            isValid = false
            frames.settle()
        }
    }

    private struct Reference { weak var link: Link? }

    private let request: (Double) -> Void
    private let now: () -> Double
    private var references: [Reference] = []
    private var watch: DispatchSourceTimer?
    private var isStepping = false
    private var timing = loom_window_timing()
    private var asked = (at: -Double.infinity, wait: 0.0)
    private var promised: (() -> Void)?
    public var frameRate: Int { timing.rate }

    public init(now: @escaping () -> Double = { LoomHostClock.now }, request: @escaping (Double) -> Void) { (self.now, self.request) = (now, request) }
    deinit { watch?.cancel() }

    private var links: [Link] { references.compactMap(\.link).filter(\.isValid) }
    public var isRunning: Bool { !links.isEmpty }

    private func gap(after link: Link) -> Double {
        guard let rate = link.rate else { return 0 }
        return loom_window_gap(timing, rate.minimum, rate.maximum, rate.preferred)
    }

    public func makeDisplayLink(_ step: @escaping (LoomFrameTick) -> Void) -> LoomDisplayLink? {
        let link = Link(self, target: loom_window_target(timing, now()), step)
        references.append(Reference(link: link))
        settle()
        return link
    }

    public func step(at time: Double, refresh told: Double = 0) {
        promised = nil
        let previous = frameRate
        timing = loom_window_refresh(timing, told)
        if previous != frameRate { LoomPlatformScreens.changed() }
        deliver(time, fallback: false)
    }

    public static func currentChanged() { LoomPlatformScreens.changed() }

    private func deliver(_ time: Double, fallback: Bool) {
        timing = loom_window_step(timing, time, fallback)
        let even = timing.beat
        let links = self.links
        guard !links.isEmpty else { return }
        isStepping = true
        for link in links where link.isValid && even - link.last >= gap(after: link) && (link.last < 0 || timing.target > link.target) {
            let previous = link.target
            (link.last, link.target) = (even, timing.target)
            link.step(LoomFrameTick(timestamp: min(previous, timing.target), target: timing.target, duration: timing.period))
        }
        isStepping = false
        ask(from: time)
    }

    func brings(_ draw: @escaping () -> Void) -> Bool {
        guard isRunning, asked.wait <= Self.soon, now() - asked.at <= asked.wait + Self.soon else { return false }
        promised = draw
        return true
    }

    private func settle() {
        guard !isStepping else { return }
        prune()
        guard isRunning else { return rest() }
        observe()
        ask(for: 0)
    }

    private func ask(from time: Double) {
        prune()
        let waits = links.map { loom_window_delay(timing, $0.last, gap(after: $0), time) }
        guard let wait = waits.min() else { return rest() }
        ask(for: wait)
    }

    private func ask(for wait: Double) {
        asked = (now(), wait)
        request(wait)
    }

    private func prune() { references.removeAll { $0.link?.isValid != true } }

    private func rest() {
        defer { promised.take()?() }
        guard let watch else { return }
        watch.cancel()
        self.watch = nil
        request(.infinity)
    }

    private func observe() {
        guard watch == nil else { return }
        timing.stepped = now()
        let timer = DispatchSource.makeTimerSource(queue: .main)
        timer.schedule(deadline: .now() + Self.patience, repeating: Self.patience, leeway: .milliseconds(5))
        timer.setEventHandler { [weak self] in self?.stepWithoutFrames() }
        timer.resume()
        watch = timer
    }

    func stepWithoutFrames() {
        let time = now(), shortest = links.map { gap(after: $0) }.min() ?? 0
        guard loom_window_fallback(timing, time, shortest) else { return }
        LoomPlatformScreens.changed()
        deliver(time, fallback: true)
    }
}

enum LoomPlatformScreens {
    static let givesPassedTime = true
    static var current: LoomFrameScreen? { LoomWindowFrames.current() }
    private static var observers: [Int: () -> Void] = [:]
    private static var observed = 0

    static func observe(_ changed: @escaping () -> Void) -> () -> Void {
        observed += 1
        let id = observed
        observers[id] = changed
        return { observers[id] = nil }
    }

    static func changed() { observers.sorted { $0.key < $1.key }.forEach { $0.value() } }
}
#endif
