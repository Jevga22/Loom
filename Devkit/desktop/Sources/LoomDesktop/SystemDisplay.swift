import CLoomHost
import LoomCore

enum SystemDisplay {
    static let settings = LoomDisplaySettings(reduceMotion: { LoomStandardLibrary.reduceMotion },
                                              reduceTransparency: { GlassSetting.reducesTransparency })
    private static var stop: (() -> Void)?

    static func follow(reduceTransparency: @escaping () -> Bool, observe: (@escaping () -> Void) -> () -> Void) {
        GlassSetting.reducesTransparency = reduceTransparency()
        settings.refresh()
        stop?()
        stop = observe {
            GlassSetting.reducesTransparency = reduceTransparency()
            settings.refresh()
            loom_host_redraw()
        }
    }

    static func adopt(_ runtime: LoomRuntime, given state: [String: Value]) {
        guard state[LoomDisplaySettings.motionSlot] == nil, state[LoomDisplaySettings.transparencySlot] == nil else { return }
        _ = settings.adopt(runtime)
    }
}
