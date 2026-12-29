#if LOOM_PORTABLE
import Foundation
import LoomCore
import LoomCoreAnimation

public final class LoomWindowFrames: LoomFrameScreen {
    public static var current: () -> LoomWindowFrames? = { nil }
    public static var driving: (LoomHostWindow?) -> LoomWindowFrames? = { _ in nil }
    private static let patience = 0.09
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
    private var stepped = 0.0
    private var beat = -Double.infinity
    private var target = -Double.infinity
    private var refresh: Double?
    private var period: Double { refresh ?? 1 / Double(frameRate) }
    private var asked = (at: -Double.infinity, wait: 0.0)
    private var promised: (() -> Void)?
    public private(set) var frameRate = 60

    public init(now: @escaping () -> Double = { LoomHostClock.now }, request: @escaping (Double) -> Void) { (self.now, self.request) = (now, request) }
    deinit { watch?.cancel() }

    private var links: [Link] { references.compactMap { $0.link.flatMap { $0.isValid ? $0 : nil } } }
    public var isRunning: Bool { references.contains { $0.link?.isValid == true } }

    private func gap(after link: Link) -> Double {
        guard let rate = link.rate, rate.preferred > 0 else { return 0 }
        let ratio = Double(frameRate) / Double(rate.preferred)
        let whole = ratio.rounded()
        let least = min(Double(Int.max), (ratio * 0.9 - 1e-9).rounded(.up))
        let steady = rate.minimum == rate.maximum && whole >= 1 && abs(ratio - whole) < 1e-3
        let tooSlow = least > 1 && Float(frameRate) / Float(least) < rate.minimum * 0.95
        let spacing = steady ? min(whole, Double(Int.max)) : tooSlow ? least - 1 : least
        guard spacing > 1 else { return 0 }
        return refresh.map { (spacing - 0.5) * $0 } ?? 0.9 / Double(rate.preferred) + 1e-7
    }

    public func makeDisplayLink(_ step: @escaping (LoomFrameTick) -> Void) -> LoomDisplayLink? {
        let link = Link(self, target: max(target, now() + period), step)
        references.append(Reference(link: link))
        settle()
        return link
    }

    public func step(at time: Double, refresh told: Double = 0) {
        promised = nil
        let rate = told > 0 && told.isFinite ? Int(exactly: (1 / told).rounded()) : nil
        refresh = rate == nil ? nil : told
        if let rate, frameRate != max(1, rate) {
            frameRate = max(1, rate)
            LoomPlatformScreens.changed()
        }
        refresh = refresh.map { max($0, 1 / Double(frameRate)) }
        deliver(time, even: refresh.map { even(time, $0) } ?? time)
    }

    public static func currentChanged() { LoomPlatformScreens.changed() }

    private func even(_ time: Double, _ period: Double) -> Double {
        let elapsed = time - beat
        guard elapsed < 1 else { return time }
        let next = beat + max(1, (elapsed / period + 0.2).rounded()) * period * (1 + 1e-6)
        let late = time - next
        let even = late > 0 ? next + late * 0.2 : late < period * -0.4 ? next - period * 0.08 : next
        return even - time < period ? even : max(beat, time)
    }

    private func deliver(_ time: Double, even: Double) {
        (stepped, beat, target) = (time, even, max(target, even + period))
        let links = self.links
        guard !links.isEmpty else { return }
        isStepping = true
        for link in links where link.isValid && even - link.last >= gap(after: link) && (link.last < 0 || target > link.target) {
            let previous = link.target
            (link.last, link.target) = (even, target)
            link.step(LoomFrameTick(timestamp: min(previous, target), target: target, duration: period))
        }
        isStepping = false
        settle(after: time)
    }

    func brings(_ draw: @escaping () -> Void) -> Bool {
        guard isRunning, asked.wait <= Self.soon, now() - asked.at <= asked.wait + Self.soon else { return false }
        promised = draw
        return true
    }

    private func settle(after time: Double? = nil) {
        guard !isStepping else { return }
        references.removeAll { $0.link?.isValid != true }
        guard !references.isEmpty else {
            defer { promised.take()?() }
            guard let watch else { return }
            watch.cancel()
            self.watch = nil
            return request(.infinity)
        }
        if watch == nil {
            stepped = now()
            let timer = DispatchSource.makeTimerSource(queue: .main)
            timer.schedule(deadline: .now() + Self.patience, repeating: Self.patience, leeway: .milliseconds(5))
            timer.setEventHandler { [weak self] in self?.stepWithoutFrames() }
            timer.resume()
            watch = timer
        }
        var wait = 0.0
        if let time {
            wait = links.reduce(Double.infinity) { earliest, link in
                let gap = self.gap(after: link)
                return gap == 0 ? 0 : min(earliest, max(0, link.last + gap - (refresh ?? 0) * 0.1 + 0.004 - time))
            }
        }
        asked = (now(), wait)
        request(wait)
    }

    func stepWithoutFrames() {
        let time = now(), shortest = links.map { gap(after: $0) }.min() ?? 0
        guard time - stepped >= max(Self.patience * 0.95, shortest + Self.patience / 2) else { return }
        LoomPlatformScreens.changed()
        deliver(time, even: max(beat, time))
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
