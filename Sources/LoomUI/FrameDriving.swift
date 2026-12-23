import Foundation
import LoomCore
import LoomCoreAnimation

extension LoomView {
    private static var appearanceCompletions: [() -> Void]?
    public static var isReplacingAppearance: Bool { appearanceCompletions != nil }

    public static func afterAppearanceChange(_ action: @escaping () -> Void) {
        if isReplacingAppearance { appearanceCompletions?.append(action) } else { action() }
    }

    public static func replaceAppearance(_ changes: () -> Void) {
        precondition(Thread.isMainThread)
        guard !isReplacingAppearance else { return changes() }
        LoomFrameCommit.frame(bracket: true) {
            LoomLayerTransaction.begin(animated: false)
            appearanceCompletions = []
            changes()
            while let completions = appearanceCompletions, !completions.isEmpty {
                appearanceCompletions = []
                completions.forEach { $0() }
            }
            appearanceCompletions = nil
            LoomLayerTransaction.commit()
        }
    }

    public static func beginFrameBatching() { LoomFrameCommit.beginFrames() }

    public static func endFrameBatching() { LoomFrameCommit.endFrames() }

    public static func performOnScrollFrame(_ action: @escaping () -> Void) { LoomFrameCommit.perform(action) }
}

extension LoomView: LoomFrameDriver, LoomFramePlayback {
    static let untrustedFrameRate: Double = LoomFrameClockPolicy.untrustedFrameRate

    public func loomFrames(maxFps: Double, _ tick: @escaping (Double) -> Void) -> () -> Void {
        let clock = frameClock ?? LoomFrameClock(view: self)
        frameClock = clock
        let fps = LoomFrameClockPolicy.clampedRequestedFps(maxFps, untrusted: trust == .untrusted)
        return clock.add(maxFps: fps, tick)
    }

    public func loomPauseAnimationsWhenHidden(in layer: LoomAnimatedLayer?) {
        if frameClock == nil, layer != nil { frameClock = LoomFrameClock(view: self) }
        frameClock?.pauseAnimationsWhenHidden(in: layer)
    }

    func loomScrollFrames(_ tick: @escaping (Double) -> Void) -> () -> Void {
        let clock = frameClock ?? LoomFrameClock(view: self)
        frameClock = clock
        return clock.add(maxFps: 0, fast: true, tick)
    }

    var canDeferToFrames: Bool {
        guard #available(macOS 14.0, *) else { return false }
        return loomIsVisible
    }

    public var frameClockRunning: Bool { frameClock?.isRunning ?? false }

    public var frameClockDivisor: Int { frameClock?.rateDivisor ?? 1 }

    public var frameClockPacingTransitions: Int { frameClock?.pacer.transitions ?? 0 }

    public func noteSkippedFrame() {
        guard let clock = frameClock, clock.framePeriod > 0 else { return }
        clock.noteWork(clock.framePeriod)
    }

    public static var frameRateMode: LoomFrameRateMode {
        get { LoomFramePacing.mode }
        set { LoomFramePacing.mode = newValue }
    }

    @_spi(LoomBench) public static var benchFrameRate: Int? {
        get { LoomFrameClock.benchRate }
        set { LoomFrameClock.benchRate = newValue.map(LoomFrameClockPolicy.clampedBenchRate) }
    }

    public static var frameClockProbe: ((LoomFrameSample) -> Void)? {
        get { LoomFramePacing.probe }
        set { LoomFramePacing.probe = newValue }
    }

    public var loomIsVisible: Bool {
        guard playbackActive else { return false }
        if let clock = frameClock { return clock.isVisible }
        return showsFrames(ignoringOcclusion: LoomFrameClock.assumeVisible)
    }

    public static var framesIgnoreOcclusion: Bool {
        get { LoomFrameClock.assumeVisible }
        set { LoomFrameClock.assumeVisible = newValue }
    }

}
