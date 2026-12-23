import LoomCore

final class LoomShimmerLayer: LoomActionlessCALayer {
    let band = LoomShimmerBandLayer()

    override init() {
        super.init()
        masksToBounds = true
        addSublayer(band)
    }

    override init(layer: Any) {
        super.init(layer: layer)
    }

    required init?(coder: NSCoder) { fatalError() }
}

final class LoomShimmerBandLayer: LoomActionlessCALayer {
    var sweep: LoomShimmerSweep?
    var image: LoomShimmerImageKey?
    var corner: LoomShimmerCornerKey?
    var outside: LoomShimmerOutsideLayer?
    var outsideKey: LoomShimmerOutsideKey?
    var drawnRadius: CGFloat = 0
}

struct LoomShimmerCornerKey: Hashable {
    var radius: CGFloat
    var scale: CGFloat
}

struct LoomShimmerOutsideKey: Hashable {
    var corner: LoomShimmerCornerKey
    var color: CGColor
    var space: CGColorSpace
}

struct LoomShimmerImageKey: Hashable {
    var fill: CGColor
    var shine: CGColor
    var band: CGFloat
    var vertical: Bool
    var space: CGColorSpace
}

enum LoomShimmer {
    static let animationKey = "shimmer"
    private static let lock = NSLock()
    private static var bands: [LoomShimmerImageKey: CGImage] = [:]
    private static var order: [LoomShimmerImageKey] = []
    private static var corners: [LoomShimmerCornerKey: CGImage] = [:]
    private static var outsides: [LoomShimmerOutsideKey: CGImage] = [:]
    private static var motions: [LoomShimmerMotion: LoomShimmerAnimation] = [:]
    private static let limit = LoomShimmerLayout.cacheLimit

    static func image(_ key: LoomShimmerImageKey) -> CGImage? {
        lock.lock()
        if let hit = bands[key] {
            lock.unlock()
            return hit
        }
        lock.unlock()
        guard let made = draw(key) else { return nil }
        lock.lock()
        defer { lock.unlock() }
        LoomShimmerLayout.evictFIFO(cache: &bands, order: &order, inserting: key, value: made, limit: limit)
        return made
    }

    private static func draw(_ key: LoomShimmerImageKey) -> CGImage? {
        guard let bitmap = LoomShimmerLayout.bandBitmap(band: key.band, vertical: key.vertical),
              let ctx = LoomRasterSpace.context(width: bitmap.width, height: bitmap.height, space: key.space) else { return nil }
        let rect = CGRect(origin: .zero, size: bitmap.size)
        ctx.translateBy(x: 0, y: bitmap.size.height)
        ctx.scaleBy(x: 1, y: -1)
        ctx.clear(rect)
        ctx.setFillColor(key.fill)
        ctx.fill(rect)
        ctx.clip(to: rect)
        let clear = key.shine.copy(alpha: 0) ?? key.shine
        var locations = LoomShimmerLayout.gradientLocations
        guard let gradient = CGGradient(colorsSpace: key.space, colors: [clear, key.shine, clear] as CFArray, locations: &locations) else { return nil }
        ctx.drawLinearGradient(gradient, start: .zero, end: bitmap.end, options: [])
        return ctx.makeImage()
    }

    static func layout(_ band: LoomShimmerBandLayer, _ sweep: LoomShimmerSweep) {
        guard band.contents != nil else {
            band.sweep = nil
            band.removeAnimation(forKey: animationKey)
            return
        }
        let frame = sweep.frame
        if band.frame != frame { band.frame = frame }
        guard band.sweep != sweep || band.animation(forKey: animationKey) == nil else { return }
        band.sweep = sweep
        band.removeAnimation(forKey: animationKey)
        band.add(animation(sweep.motion), forKey: animationKey)
    }

    static func animation(_ m: LoomShimmerMotion) -> LoomShimmerAnimation {
        if let hit = motions[m] { return hit }
        let made = LoomShimmerAnimations.make(
            vertical: m.vertical,
            travel: m.travel,
            duration: m.duration,
            isStatic: m.isStatic,
            groupDuration: LoomShimmerLayout.staticGroupDuration(m.duration)
        )
        if motions.count >= 64 { motions.removeAll() }
        motions[m] = made
        return made
    }

    private static func nineSlice(radius: CGFloat, scale: CGFloat, space: CGColorSpace, draw: (CGContext, CGRect, CGFloat) -> Void) -> CGImage? {
        guard let slice = LoomShimmerLayout.nineSlice(radius: radius, scale: scale),
              let ctx = LoomRasterSpace.context(width: slice.side, height: slice.side, space: space) else { return nil }
        draw(ctx, slice.bounds, slice.radius)
        return ctx.makeImage()
    }

    static func cornerImage(_ key: LoomShimmerCornerKey) -> CGImage? {
        lock.lock()
        defer { lock.unlock() }
        if let hit = corners[key] { return hit }
        let image = nineSlice(radius: key.radius, scale: key.scale, space: LoomRasterSpace.sRGB) { ctx, rect, r in
            ctx.clear(rect)
            ctx.setFillColor(LoomTheme.rgb(0))
            ctx.addPath(CGPath(roundedRect: rect, cornerWidth: r, cornerHeight: r, transform: nil))
            ctx.fillPath()
        }
        guard let image else { return nil }
        if corners.count >= limit { corners.removeAll() }
        corners[key] = image
        return image
    }

    static func outsideImage(_ key: LoomShimmerOutsideKey) -> CGImage? {
        lock.lock()
        defer { lock.unlock() }
        if let hit = outsides[key] { return hit }
        let image = nineSlice(radius: key.corner.radius, scale: key.corner.scale, space: key.space) { ctx, rect, r in
            ctx.setBlendMode(.copy)
            ctx.setFillColor(key.color)
            ctx.fill(rect)
            ctx.setFillColor(LoomTheme.rgb(0, 0))
            ctx.addPath(CGPath(roundedRect: rect, cornerWidth: r, cornerHeight: r, transform: nil))
            ctx.fillPath()
        }
        guard let image else { return nil }
        if outsides.count >= limit { outsides.removeAll() }
        outsides[key] = image
        return image
    }

    private static func stretch(_ layer: LoomShimmerHostLayer, _ image: CGImage, scale: CGFloat) {
        layer.contents = image
        layer.contentsScale = scale
        layer.contentsCenter = LoomShimmerLayout.contentsCenter(pixelWidth: image.width)
    }

    static func applyCorner(_ host: LoomShimmerHostLayer, _ band: LoomShimmerBandLayer, radius: CGFloat, scale: CGFloat) {
        let key = LoomShimmerCornerKey(radius: radius, scale: LoomShimmerLayout.effectiveScale(scale))
        guard radius > 0, let image = cornerImage(key) else {
            if host.mask is LoomShimmerCornerMask { host.mask = nil }
            band.corner = nil
            return
        }
        let mask = (host.mask as? LoomShimmerCornerMask) ?? LoomShimmerCornerMask()
        if band.corner != key || mask.contents == nil {
            band.corner = key
            stretch(mask, image, scale: key.scale)
        }
        if mask.frame != host.bounds { mask.frame = host.bounds }
        if host.mask !== mask { host.mask = mask }
    }

    static func applyOutside(_ host: LoomShimmerHostLayer, _ band: LoomShimmerBandLayer, color: CGColor?, radius: CGFloat, scale: CGFloat, space: CGColorSpace) {
        let key = color.map { LoomShimmerOutsideKey(corner: LoomShimmerCornerKey(radius: radius, scale: LoomShimmerLayout.effectiveScale(scale)), color: $0, space: space) }
        guard radius > 0, let key, let image = outsideImage(key) else {
            band.outside?.removeFromSuperlayer()
            band.outside = nil
            band.outsideKey = nil
            return
        }
        let outside: LoomShimmerOutsideLayer
        if let current = band.outside {
            outside = current
        } else {
            outside = LoomShimmerOutsideLayer()
            host.insertSublayer(outside, above: band)
            band.outside = outside
        }
        if band.outsideKey != key {
            band.outsideKey = key
            stretch(outside, image, scale: key.corner.scale)
        }
        if outside.frame != host.bounds { outside.frame = host.bounds }
    }

    static func remove(_ band: LoomShimmerBandLayer, from host: LoomShimmerHostLayer) {
        band.outside?.removeFromSuperlayer()
        band.outside = nil
        band.removeFromSuperlayer()
        if host.mask is LoomShimmerCornerMask { host.mask = nil }
    }
}
