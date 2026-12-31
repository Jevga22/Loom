#if LOOM_PORTABLE
import CLoomHost
import Foundation
import LoomAudio
import LoomRenderer

enum HostAudio {
    private static var unknown: Set<String> = []

    static func install() {
        #if !os(Windows)
        loom_host_attend { RunLoopAlarm.attend { _ = RunLoop.main.run(mode: .default, before: .distantPast) } }
        #elseif !LOOM_PLATFORM_SERVICES
        loom_host_attend { RunLoopAlarm.attend(Desktop.runMainQueue) }
        #endif
        if LoomAudio.soundLoader == nil {
            LoomAudio.soundLoader = { name, finish in
                if unknown.count < 256, unknown.insert(name).inserted { Log.warn("no sound \"\(name)\"") }
                finish(nil)
            }
        }
        LoomAudio.install()
    }
}
#endif
