import Foundation
import LoomCore

public enum LoomCaches {
    private static var pressure: DispatchSourceMemoryPressure?

    public static var textBytes: Int { TextRasterizer.shared.cacheBytes }
    public static var imageBytes: Int {
        ImageLayer.cache.bytes + LoomDrawnBox.cache.bytes + FlatImageKey.cache.bytes + LoomImagePipeline.cachedBytes
            + RadialRaster.cache.bytes + BarLayer.knobs.bytes + LoomStoryRingImage.cache.bytes
    }
    public static var vectorBytes: Int { LoomVectorRender.cache.bytes + LoomIconRaster.shared.statistics.bytes }

    public static func purge() {
        TextRasterizer.shared.purge()
        LoomSharedTextBoxes.shared.removeAll()
        LoomGlyphInk.shared.purge()
        ImageLayer.cache.removeAll()
        LoomDrawnBox.cache.removeAll()
        FlatImageKey.cache.removeAll()
        LoomImagePipeline.purge()
        LoomVectorRender.cache.removeAll()
        LoomIconRaster.shared.removeAll()
        RadialRaster.cache.removeAll()
        BarLayer.knobs.removeAll()
        LoomStoryRingImage.cache.removeAll()
        SpinnerLayer.purgeFrames()
        LoomWallpaperGradient.purgeImages()
        FireTimerPainter.masks.removeAll()
        LoomShaderSurfacePool.shared.removeAll()
        LoomDocumentCache.purge()
        LoomUserPrelude.purgeRetained()
    }

    private static var reliefGeneration = 0

    public static func relieveAllocatorSoon(after delay: Double = 2) {
        reliefGeneration += 1
        let generation = reliefGeneration
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) {
            guard generation == reliefGeneration else { return }
            DispatchQueue.global(qos: .utility).async {
                _ = malloc_zone_pressure_relief(nil, 0)
            }
        }
    }

    static func watchMemoryPressure() {
        guard pressure == nil else { return }
        let source = DispatchSource.makeMemoryPressureSource(eventMask: [.warning, .critical], queue: .main)
        source.setEventHandler { purge() }
        source.resume()
        pressure = source
    }
}
