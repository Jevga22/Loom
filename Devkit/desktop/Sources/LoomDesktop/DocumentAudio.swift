#if LOOM_PORTABLE
import CLoomHost
import Foundation
import LoomAudio
import LoomCore
import LoomRenderer
import LoomUI

final class HostAudio: LoomAudioDevice {
    private static weak var mixer: LoomAudioMixer?
    private static var block: [Float] = []

    static func install() {
        #if !os(Windows)
        loom_host_attend { RunLoopAlarm.attend { _ = RunLoop.main.run(mode: .default, before: .distantPast) } }
        #elseif !LOOM_PLATFORM_SERVICES
        loom_host_attend { RunLoopAlarm.attend(Desktop.runMainQueue) }
        #endif
        LoomAudioTimers.shared = LoomAudioDispatchTimers(queue: DispatchQueue(label: "loom.audio.timers"), wake: loom_host_signal)
        LoomAudioMixer.makeDevice = { mixer in
            HostAudio.mixer = mixer
            return HostAudio()
        }
        if LoomAudio.soundLoader == nil {
            LoomAudio.soundLoader = { name, finish in
                SoundFiles.reportUnknown(name)
                finish(nil)
            }
        }
        LoomAudio.install()
    }

    var isRendering: Bool { loom_audio_playing() }

    func start() -> Bool {
        loom_audio_start({ frames in
            guard let mixer = HostAudio.mixer else { return }
            if HostAudio.block.count != Int(frames) * 2 { HostAudio.block = [Float](repeating: 0, count: Int(frames) * 2) }
            mixer.render(into: &HostAudio.block)
            loom_audio_queue(HostAudio.block, HostAudio.block.count)
        }, {
            LoomAudioTimers.shared.main { HostAudio.mixer?.deviceLost() }
        })
    }

    func pause() { loom_audio_pause() }
}
#endif
