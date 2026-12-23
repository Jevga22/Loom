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
        let supported: Bool
        if #available(macOS 14.0, *) { supported = true } else { supported = false }
        return LoomFrameDrivingPolicy.canDeferToFrames(supportsOS: supported, isVisible: loomIsVisible)
    }

    public var frameClockRunning: Bool { frameClock?.isRunning ?? false }

    public var frameClockDivisor: Int { LoomFrameDrivingPolicy.resolvedDivisor(frameClock?.rateDivisor) }

    public var frameClockPacingTransitions: Int { LoomFrameDrivingPolicy.resolvedTransitions(frameClock?.pacer.transitions) }

    public func noteSkippedFrame() {
        guard let period = LoomFrameDrivingPolicy.shouldNoteSkippedFrame(framePeriod: frameClock?.framePeriod) else { return }
        frameClock?.noteWork(period)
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
        LoomFrameDrivingPolicy.isVisible(
            playbackActive: playbackActive,
            clockVisible: frameClock?.isVisible,
            ignoresOcclusionVisible: showsFrames(ignoringOcclusion: LoomFrameClock.assumeVisible)
        )
    }

    public static var framesIgnoreOcclusion: Bool {
        get { LoomFrameClock.assumeVisible }
        set { LoomFrameClock.assumeVisible = newValue }
    }

}
