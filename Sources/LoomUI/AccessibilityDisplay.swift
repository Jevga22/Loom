import Foundation
import LoomCore

public enum LoomAccessibilityDisplay {
    private static let settings = LoomDisplaySettings(reduceMotion: { LoomView.input.reducesMotion },
                                                      reduceTransparency: { LoomView.input.reducesTransparency })
    private static var observer: LoomEventMonitor?

    public static var reduceMotion: () -> Bool {
        get { settings.reduceMotion }
        set { settings.reduceMotion = newValue }
    }

    public static var reduceTransparency: () -> Bool {
        get { settings.reduceTransparency }
        set { settings.reduceTransparency = newValue }
    }

    private static let motionSource: Void = {
        LoomStandardLibrary.reduceMotionSource = (
            current: { LoomView.input.reducesMotion },
            observe: { LoomView.input.onAccessibilityChange($0).cancel })
    }()

    static func installMotionSource() {
        _ = motionSource
    }

    static func seeded(_ state: [String: Value], for document: Document) -> [String: Value] {
        installMotionSource()
        return settings.seeded(state, for: document)
    }

    static func adopt(_ runtime: LoomRuntime) {
        guard settings.adopt(runtime), observer == nil else { return }
        observer = LoomView.input.onAccessibilityChange { refresh() }
    }

    public static func refresh() {
        settings.refresh()
    }
}
