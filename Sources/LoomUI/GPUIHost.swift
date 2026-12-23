#if (DEBUG || LOOM_BENCH) && os(macOS)
import Foundation

enum LoomGPUIRenderer {
    static var shared: ValueTransformer? = {
        guard let path = ProcessInfo.processInfo.environment["LOOM_GPUI_BUNDLE"], path.hasPrefix("/"),
              let type = Bundle(path: path)?.principalClass as? ValueTransformer.Type else {
            NSLog("Loom GPUI: no renderer at LOOM_GPUI_BUNDLE, windows stay on Core Animation")
            return nil
        }
        return type.init()
    }()

    static func call(_ arguments: [Any]) -> Any? { shared?.transformedValue(arguments) }

    static func isReady(_ surface: NSNumber) -> Bool { (call(["ready", surface]) as? NSNumber)?.boolValue ?? true }

    static func succeeds(_ arguments: [Any]) -> Bool { (call(arguments) as? NSNumber)?.boolValue ?? false }
}

typealias LoomGPUIWindowSurface = GPUIWindowSurface<GPUIWindowMirror>

extension GPUIWindowSurface where Backend == GPUIWindowMirror {
    var statistics: GPUIMirror.Statistics { backend?.mirror.statistics ?? GPUIMirror.Statistics() }
    var submitSeconds: Double { backend?.submitSeconds ?? 0 }

    func takeEncodingTimes() -> [Double]? {
        backend?.handle.flatMap { LoomGPUIRenderer.call(["encodingTimes", $0]) as? [Double] }
    }

    func pass(at driven: Double? = nil) {
        backend?.submitSeconds = 0
        autoreleasepool { present(at: driven) }
    }
}

enum LoomGPUIHost {
    static var enabled = ProcessInfo.processInfo.environment["LOOM_BACKEND"] == "gpui"
    static var surfaces: [ObjectIdentifier: LoomGPUIWindowSurface] = [:]

    static var driven = false

    static func pass() {
        guard !driven else { return }
        for (id, surface) in surfaces {
            if surface.window == nil {
                surface.release()
                surfaces[id] = nil
            } else {
                surface.pass()
            }
        }
    }
}
#endif
