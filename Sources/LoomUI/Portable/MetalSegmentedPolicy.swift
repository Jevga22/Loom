import Foundation
import LoomCore

struct LoomGlassSegmentedFrame {
    var layout: MetalGlassSegmentedLayout
    var state: MetalGlassSegmentedLens.State
    var dark: Bool
    var key: Bool
    var origin: CGPoint

    var core: GlassProgramSegmented { GlassProgramSegmented(layout: layout, state: state, dark: dark, key: key, origin: origin) }
    var pillOffset: Double { core.pillOffset }
    var labelOffset: Double { core.labelOffset }
}

enum LoomGlassSegmentedScenes {
    private static var cache: [String: MetalGlassScene] = [:]

    static func scene(_ name: String) -> MetalGlassScene? {
        if let s = cache[name] { return s }
        let s = MetalGlassControlScenes.scene(name)
        cache[name] = s
        return s
    }

    static func platter(_ size: MetalGlassSegmentSize, dark: Bool, key: Bool) -> MetalGlassScene? {
        scene("\(size.rawValue)_\(dark ? "dark" : "light")_\(key ? "key" : "nonkey")")
    }

    static func lens(frame: CGRect, canvas: [Double], scale: Double) -> MetalGlassScene? {
        MetalGlassControlScenes.lens(frame: frame, canvas: canvas, scale: scale)
    }
}
