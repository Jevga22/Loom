import CLoomBridge
import LoomBridge

enum SceneVignette3D {
    static func intensity(_ value: Float, linear: Bool = false, ascii: Bool = false) -> Float {
        guard value.isFinite, !linear, !ascii else { return 0 }
        return max(0, min(1, value))
    }

    final class Gains {
        fileprivate var cache: LoomBridgeObject?
        fileprivate(set) var bytes = 0

        func clear() {
            cache = nil
            bytes = 0
        }
    }

    @discardableResult
    static func apply(_ value: Float, width: Int, height: Int, pixels: inout [UInt8], gains: Gains = Gains()) -> Bool {
        if gains.cache == nil { gains.cache = try? LoomBridgeObject(loom_raster_gains()) }
        guard let cache = gains.cache else { return false }
        let bytes = withExtendedLifetime(cache) {
            loom_raster_vignette(cache.id, value, width, height, &pixels, pixels.count)
        }
        guard bytes > 0 else { return false }
        gains.bytes = bytes
        return true
    }
}
