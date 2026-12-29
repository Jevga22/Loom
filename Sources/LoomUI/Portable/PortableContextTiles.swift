#if LOOM_PORTABLE
import CLoomBridge
import Foundation
import LoomBridge
import LoomCore
import LoomGeometry
import LoomNavigation

final class LoomContextPaintTiles {
    private let tiles = try? LoomBridgeObject(loom_picture_tiles_open())
    private var layers: [UInt64: SimpleLayer] = [:]
    private let texts = LoomContextTexts()
    var plan: LoomContextPaint?
    private(set) var paintedPixels = 0

    var isStale: Bool { tiles?.use(loom_picture_tiles_stale) ?? false }

    func invalidate(_ rect: CGRect? = nil) {
        tiles?.use { loom_picture_tiles_invalidate($0, rect == nil, LoomPictureRect(rect ?? .zero)) }
    }

    func layers(size: CGSize, scale: CGFloat, visible: CGRect) -> [SimpleLayer] {
        guard let tiles else { return [] }
        loom_picture_tiles_prepare(tiles.id, size.width, size.height, scale, plan != nil, LoomPictureRect(visible))
        var shown: [SimpleLayer] = []
        while true {
            let tile = tiles.use(loom_picture_tiles_next)
            switch Int(tile.kind) {
            case LOOM_TILE_PAINT:
                if let plan, let canvas = LoomLayerCanvas(covering: tile.device.rect) {
                    paintedPixels += canvas.width * canvas.height
                    let context = LoomContextCanvas(layer: canvas.layer, texts: texts)
                    context.scale(x: scale, y: scale)
                    plan.replay(on: context, dirtyRect: tile.frame.rect)
                    canvas.layer.use { loom_picture_tiles_painted(tiles.id, $0) }
                } else {
                    loom_picture_tiles_painted(tiles.id, 0)
                }
            case LOOM_TILE_RETIRE:
                layers[tile.key] = nil
            case LOOM_TILE_CLEAR:
                layers[tile.key]?.contents = nil
            case LOOM_TILE_UPDATE, LOOM_TILE_SHOW:
                let layer = layers[tile.key] ?? SimpleLayer()
                if tile.kind == LOOM_TILE_UPDATE || layer.contents == nil {
                    var bytes = [UInt8](repeating: 0, count: tile.width * tile.height * 4)
                    guard loom_picture_tiles_read(tiles.id, tile.key, &bytes, bytes.count) == LOOM_BRIDGE_DONE else { continue }
                    layer.contentsScale = scale
                    layer.frame = tile.frame.rect
                    layer.contents = LoomBitmap.image(bytes, width: tile.width, height: tile.height, bytesPerRow: tile.width * 4, space: LoomRasterSpace.sRGB)
                    layers[tile.key] = layer
                }
                if layer.contents != nil { shown.append(layer) }
            default: return shown
            }
        }
    }
}

public extension LoomView {
    func setContextualPaint(_ paint: LoomContextPaint?) {
        guard let contextPaint else { return }
        contextPaint.plan = paint
        contextPaint.invalidate()
        LoomHostMotion.requestFrame(in: window)
    }

    func setContextualPaint(_ paint: LoomContextPaint?, invalidating rect: CGRect) {
        guard let contextPaint else { return }
        contextPaint.plan = paint
        guard !rect.isNull, !rect.isEmpty else { return }
        contextPaint.invalidate(rect)
        LoomHostMotion.requestFrame(in: window)
    }

    func contextPaintLayers(visible: CGRect) -> [SimpleLayer] {
        contextPaint?.layers(size: bounds.size, scale: backingScaleFactor, visible: visible) ?? []
    }
}
#endif
