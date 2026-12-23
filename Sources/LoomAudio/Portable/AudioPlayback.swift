import LoomSIMD
import LoomUI

enum LoomAudioVoiceKind {
    case stereo, spatial, music
}

protocol LoomAudioPlayer: AnyObject {
    var volume: Float { get set }
    var pan: Float { get set }
    var rate: Float { get set }
    var position: SIMD3<Float> { get set }
    var usesHRTF: Bool { get set }
    var isPlaying: Bool { get }
    var isAttached: Bool { get }
    var bufferBytes: Int { get }
    func load(_ clip: LoomAudioClip, loop: Bool, from offset: Double)
    func play()
    func pause()
    func stop()
    func service()
}

protocol LoomAudioGraph: AnyObject {
    func attach()
    func detach()
    func setVolumes(master: Float, effects: Float, music: Float)
    func setDistance(maximum: Float, rolloff: Float)
    func setListener(_ listener: LoomAudioListener)
    func makePlayer(_ kind: LoomAudioVoiceKind) -> LoomAudioPlayer
}

protocol LoomAudioDriver: AnyObject {
    var failed: Bool { get }
    var isRunning: Bool { get }
    var reconfigured: (() -> Void)? { get set }
    var resumed: (() -> Void)? { get set }
    func makeGraph() -> LoomAudioGraph
    func start() -> Bool
    func pause()
    func stop()
    func isRendering() -> Bool
    func renderOffline(_ frames: Int) -> Int?
}
