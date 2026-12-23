import AppKit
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

final class LoomIconImageRep: NSImageRep {
    public let drawing: LoomIconDrawing

    public init(_ drawing: LoomIconDrawing) {
        self.drawing = drawing
        super.init()
        size = drawing.vector.size
        hasAlpha = true
        isOpaque = false
        pixelsWide = NSImageRepMatchesDevice
        pixelsHigh = NSImageRepMatchesDevice
    }

    public required init?(coder: NSCoder) {
        return nil
    }

    public override func draw() -> Bool {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
        drawing.draw(in: ctx, rect: CGRect(origin: .zero, size: size), flipped: false)
        return true
    }

    public override func copy(with zone: NSZone? = nil) -> Any {
        let copy = LoomIconImageRep(drawing)
        copy.size = size
        return copy
    }
}

final class LoomIconColoredMemo: @unchecked Sendable {
    private let lock = NSLock()
    private weak var image: CGImage?

    func image(_ bitmap: LoomIconBitmap) -> CGImage? {
        lock.lock()
        defer { lock.unlock() }
        if let image { return image }
        let made = bitmap.colored()
        image = made
        return made
    }

    var isHeld: Bool {
        lock.lock()
        defer { lock.unlock() }
        return image != nil
    }
}

public final class LoomIconMaskRep: NSImageRep {
    public let bitmap: LoomIconBitmap
    private let memo = LoomIconColoredMemo()

    public init(_ bitmap: LoomIconBitmap, size: NSSize) {
        self.bitmap = bitmap
        super.init()
        self.size = size
        hasAlpha = true
        isOpaque = false
        pixelsWide = bitmap.image.width
        pixelsHigh = bitmap.image.height
    }

    public required init?(coder: NSCoder) {
        return nil
    }

    public var colored: CGImage? { memo.image(bitmap) }

    public var holdsColored: Bool { memo.isHeld }

    func bitmapRep() -> NSImageRep {
        guard let image = colored else { return self }
        let rep = NSBitmapImageRep(cgImage: image)
        rep.size = size
        return rep
    }

    public override func draw() -> Bool {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
        bitmap.draw(in: ctx, rect: CGRect(origin: .zero, size: size))
        return true
    }

    public override func copy(with zone: NSZone? = nil) -> Any {
        LoomIconMaskRep(bitmap, size: size)
    }
}

final class LoomIconImageState: @unchecked Sendable {
    let lock = NSRecursiveLock()
    var vector: LoomVector?
    var scaling: LoomVectorTable.Scaling = .vector
    var raster: LoomIconRaster?
    var rastered: Set<Int> = []
    var masks: [LoomIconMaskRep] = []
}

final class LoomIconImage: NSImage, @unchecked Sendable {
    private let state = LoomIconImageState()

    public var vector: LoomVector? { state.vector }
    public var scaling: LoomVectorTable.Scaling { state.scaling }

    public static func make(_ vector: LoomVector, scaling: LoomVectorTable.Scaling, raster: LoomIconRaster = .shared) -> LoomIconImage? {
        guard LoomIconImagePlan.acceptsVectorSize(vector.size) else { return nil }
        let image = LoomIconImage(size: vector.size)
        image.state.vector = vector
        image.state.scaling = scaling
        image.state.raster = raster
        if scaling == .vector { image.addRepresentation(LoomIconImageRep(LoomIconDrawing(vector))) }
        return image
    }

    public var rasteredScales: [Int] {
        state.lock.lock()
        defer { state.lock.unlock() }
        return state.rastered.sorted()
    }

    public func prepare(scale: Int) {
        state.lock.lock()
        defer { state.lock.unlock() }
        guard LoomIconImagePlan.shouldPrepare(scale: scale, rastered: state.rastered), let vector = state.vector, let raster = state.raster, let bitmap = raster.bitmap(vector, size: vector.size, scale: CGFloat(scale)) else { return }
        if bitmap.isMask {
            let rep = LoomIconMaskRep(bitmap, size: vector.size)
            state.masks.append(rep)
            addRepresentation(rep)
        } else {
            let rep = NSBitmapImageRep(cgImage: bitmap.image)
            rep.size = vector.size
            addRepresentation(rep)
        }
        state.rastered.insert(scale)
    }

    public override func bestRepresentation(for rect: NSRect, context: NSGraphicsContext?, hints: [NSImageRep.HintKey: Any]?) -> NSImageRep? {
        state.lock.lock()
        defer { state.lock.unlock() }
        for scale in LoomIconRasterPolicy.scales(density: LoomIconImage.density(rect: rect, size: size, context: context, hints: hints)) { prepare(scale: scale) }
        let best = super.bestRepresentation(for: rect, context: context, hints: hints)
        guard let best, best.pixelsWide > 0 else { return best }
        let maskIndex = LoomIconImagePlan.matchingMaskIndex(
            pixelsWide: best.pixelsWide,
            pixelsHigh: best.pixelsHigh,
            maskSizes: state.masks.map { (width: $0.pixelsWide, height: $0.pixelsHigh) }
        )
        let mask = (best as? LoomIconMaskRep) ?? maskIndex.map { state.masks[$0] }
        return mask?.bitmapRep() ?? best
    }

    public override func copy(with zone: NSZone? = nil) -> Any {
        guard let vector = state.vector, let raster = state.raster, let copy = LoomIconImage.make(vector, scaling: state.scaling, raster: raster) else { return super.copy(with: zone) }
        copy.size = size
        for scale in rasteredScales { copy.prepare(scale: scale) }
        return copy
    }

    static func density(rect: NSRect, size: NSSize, context: NSGraphicsContext?, hints: [NSImageRep.HintKey: Any]?) -> CGFloat? {
        let device: CGAffineTransform
        if let ctm = hints?[.ctm] as? AffineTransform {
            device = CGAffineTransform(a: ctm.m11, b: ctm.m12, c: ctm.m21, d: ctm.m22, tx: 0, ty: 0)
        } else if let ctm = hints?[.ctm] as? NSAffineTransform {
            let t = ctm.transformStruct
            device = CGAffineTransform(a: t.m11, b: t.m12, c: t.m21, d: t.m22, tx: 0, ty: 0)
        } else if let cg = context?.cgContext {
            device = cg.userSpaceToDeviceSpaceTransform
        } else {
            return nil
        }
        return LoomIconRasterPolicy.density(device, drawing: size, in: rect)
    }
}
