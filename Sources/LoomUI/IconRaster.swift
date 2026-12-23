import LoomCore

public struct LoomIconBitmap {
    public let image: CGImage
    public let color: CGColor?

    public var isMask: Bool { color != nil }
    public var bytes: Int { LoomIconImagePlan.bitmapBytes(bytesPerRow: image.bytesPerRow, height: image.height) }

    public func colored(tint: CGColor? = nil) -> CGImage? {
        guard let fill = tint ?? color else { return image }
        let rect = CGRect(x: 0, y: 0, width: image.width, height: image.height)
        return LoomBitmap.draw(width: image.width, height: image.height, space: LoomRasterSpace.sRGB) { ctx in
            paint(in: ctx, rect: rect, fill: fill)
        }
    }

    public func draw(in ctx: CGContext, rect: CGRect, tint: CGColor? = nil) {
        guard LoomIconDrawPlan.shouldDraw(rect: rect) else { return }
        let fill = tint ?? color
        switch LoomIconDrawPlan.paintMode(isMask: isMask, hasFill: fill != nil) {
        case .direct:
            ctx.draw(image, in: rect)
        case .mask, .tintedLayer:
            guard let fill else { return }
            paint(in: ctx, rect: rect, fill: fill)
        }
    }

    private func paint(in ctx: CGContext, rect: CGRect, fill: CGColor) {
        let mode = LoomIconDrawPlan.paintMode(isMask: isMask, hasFill: true)
        ctx.saveGState()
        if mode == .mask {
            ctx.clip(to: rect, mask: image)
        } else {
            ctx.beginTransparencyLayer(auxiliaryInfo: nil)
            ctx.draw(image, in: rect)
            ctx.setBlendMode(.sourceIn)
        }
        ctx.setFillColor(fill)
        ctx.fill(rect)
        if mode == .tintedLayer { ctx.endTransparencyLayer() }
        ctx.restoreGState()
    }
}

public final class LoomIconRaster {
    public typealias Statistics = LoomIconRasterStatistics

    public static let shared = LoomIconRaster(byteLimit: LoomIconDrawPlan.defaultByteLimit, countLimit: LoomIconDrawPlan.defaultCountLimit)

    private static let black = CGColor.loomSRGB(red: 0, green: 0, blue: 0, alpha: 1)

    private let cache: LoomIconRasterCache<VectorPrepared>

    public init(byteLimit: Int, countLimit: Int) {
        self.cache = LoomIconRasterCache(byteLimit: byteLimit, countLimit: countLimit)
    }

    public static func solidColor(_ content: VectorContent) -> UInt32? {
        LoomIconRasterPolicy.solidColor(content)
    }

    public func bitmap(_ vector: LoomVector, size: CGSize? = nil, scale: CGFloat) -> LoomIconBitmap? {
        let size = size ?? vector.size
        guard let (pw, ph) = LoomIconRasterPolicy.pixelSize(size: size, scale: scale) else { return nil }
        let solid = LoomIconRaster.solidColor(vector.content)
        let color = solid.map { LoomVectorRender.color($0) }
        let image = cache.image(vector, width: pw, height: ph, mask: solid != nil, prepare: { VectorPrepared(vector.content) }) { prepared in
            solid == nil
                ? LoomVectorRender.render(vector, prepared, width: pw, height: ph, size: size, current: LoomIconRaster.black, tint: nil)
                : LoomIconRaster.mask(vector, prepared, width: pw, height: ph, size: size)
        }
        return image.map { LoomIconBitmap(image: $0, color: color) }
    }

    public func image(_ vector: LoomVector, size: CGSize? = nil, scale: CGFloat, tint: CGColor? = nil) -> CGImage? {
        bitmap(vector, size: size, scale: scale)?.colored(tint: tint)
    }

    static func mask(_ vector: LoomVector, _ prepared: VectorPrepared, width pw: Int, height ph: Int, size: CGSize) -> CGImage? {
        guard let ctx = CGContext(data: nil, width: pw, height: ph, bitsPerComponent: 8, bytesPerRow: pw, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.alphaOnly.rawValue) else { return nil }
        let scale = LoomIconDrawPlan.maskScale(pixelWidth: pw, pixelHeight: ph, size: size)
        ctx.scaleBy(x: scale.x, y: scale.y)
        ctx.translateBy(x: 0, y: size.height)
        ctx.scaleBy(x: 1, y: -1)
        LoomVectorRender.draw(vector, prepared, in: ctx, rect: CGRect(origin: .zero, size: size), current: LoomIconRaster.black, tint: nil)
        return ctx.makeImage()
    }

    public var statistics: Statistics { cache.statistics }

    public func removeAll() { cache.removeAll() }
}

public final class LoomIconDrawing {
    public let vector: LoomVector
    private let prepared: VectorPrepared
    private static let black = CGColor.loomSRGB(red: 0, green: 0, blue: 0, alpha: 1)

    public init(_ vector: LoomVector) {
        self.vector = vector
        self.prepared = VectorPrepared(vector.content)
    }

    public func draw(in ctx: CGContext, rect: CGRect, flipped: Bool) {
        guard LoomIconDrawPlan.shouldDraw(rect: rect) else { return }
        ctx.saveGState()
        if !flipped {
            ctx.translateBy(x: 0, y: LoomIconDrawPlan.unflippedTranslateY(rect: rect))
            ctx.scaleBy(x: 1, y: -1)
        }
        LoomVectorRender.draw(vector, prepared, in: ctx, rect: rect, current: LoomIconDrawing.black, tint: nil)
        ctx.restoreGState()
    }
}
