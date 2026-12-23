import LoomCoreAnimation

public struct LoomFrameTick: Equatable {
    public let timestamp: Double
    public let target: Double
    public let duration: Double

    public init(timestamp: Double, target: Double, duration: Double = 0) {
        self.timestamp = timestamp
        self.target = target
        self.duration = duration
    }
}

public protocol LoomDisplayLink: AnyObject {
    func setRate(_ rate: LoomFrameRatePreference?)
    func invalidate()
}

public protocol LoomFrameHost: AnyObject {
    var frameWindow: LoomHostWindow? { get }
    var frameScreenRate: Int? { get }
    func showsFrames(ignoringOcclusion: Bool) -> Bool
    func makeDisplayLink(_ step: @escaping (LoomFrameTick) -> Void) -> LoomDisplayLink?
    func observeFrameWindow(_ window: LoomHostWindow, _ changed: @escaping () -> Void) -> () -> Void
}

public protocol LoomFramePlayback: AnyObject {
    var playbackActive: Bool { get }
}

public protocol LoomFrameScreen: AnyObject {
    var frameRate: Int { get }
    func makeDisplayLink(_ step: @escaping (LoomFrameTick) -> Void) -> LoomDisplayLink?
}

public protocol LoomAnimatedLayer: LoomHostLayer {
    func pauseAnimations()
    func resumeAnimations()
    func resetAnimations()
    func holdAnimations(at time: Double)
    func timingTracks(for keys: [String]) -> [LoomAnimationTimingTrack]
}

public protocol LoomSampledLayer: LoomHostLayer {
    var opacity: Float { get set }
    var contents: Any? { get set }
    func setTranslation(_ value: Double, vertical: Bool)
}
