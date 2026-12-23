import Foundation
import LoomGeometry

public enum LoomGPUICaptureRuntimePlan {
    public static let defaultScale: CGFloat = 2
    public static let defaultFrame = CGRect(x: 0, y: 0, width: 1080, height: 800)
    public static let defaultBenchRate = 60
    public static let headlessEnvKey = "LOOM_HEADLESS"
    public static let dumpEnvKey = "LOOM_GPUI_DUMP"

    public static func isHeadlessEnabled(_ value: String?) -> Bool {
        value == "1"
    }
}
