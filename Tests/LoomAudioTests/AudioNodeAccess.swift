import AVFoundation
@testable import LoomAudio

extension LoomAudioEngine {
    var engine: AVAudioEngine { nodes!.engine }
}

extension LoomAudioSession {
    private var nodes: LoomAudioNodeGraph { graph as! LoomAudioNodeGraph }
    var mixer: AVAudioMixerNode { nodes.mixer }
    var effects: AVAudioMixerNode { nodes.effects }
    var musicMixer: AVAudioMixerNode { nodes.musicMixer }
    var environment: AVAudioEnvironmentNode? { nodes.environment }
    var mainBus: AVAudioNodeBus { nodes.mainBus }
}
