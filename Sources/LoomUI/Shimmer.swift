import LoomCore

final class LoomShimmerLayer: LoomActionlessLayer {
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

final class LoomShimmerBandLayer: LoomActionlessLayer {
    var sweep: LoomShimmerSweep?
    var image: LoomShimmerImageKey?
    var corner: LoomShimmerCornerKey?
    var outside: LoomShimmerOutsideLayer?
    var outsideKey: LoomShimmerOutsideKey?
    var drawnRadius: CGFloat = 0
}

final class LoomShimmerCornerMask: LoomShimmerSliceLayer {}

final class LoomShimmerOutsideLayer: LoomShimmerSliceLayer {}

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
    private static let motions = LoomShimmerAnimations<LoomShimmerMotion>()
    private static let limit = 16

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
        if bands[key] == nil {
            if order.count >= limit { bands.removeValue(forKey: order.removeFirst()) }
            order.append(key)
        }
        bands[key] = made
        return made
    }

    private static func draw(_ key: LoomShimmerImageKey) -> CGImage? {
        let size = key.vertical ? CGSize(width: 16, height: key.band) : CGSize(width: key.band, height: 16)
        let w = Int(size.width.rounded(.up)), h = Int(size.height.rounded(.up))
        guard w > 0, h > 0, let ctx = LoomRasterSpace.context(width: w, height: h, space: key.space) else { return nil }
        let rect = CGRect(origin: .zero, size: size)
        ctx.translateBy(x: 0, y: size.height)
        ctx.scaleBy(x: 1, y: -1)
        ctx.clear(rect)
        ctx.setFillColor(key.fill)
        ctx.fill(rect)
        ctx.clip(to: rect)
        let clear = key.shine.copy(alpha: 0) ?? key.shine
        var locations: [CGFloat] = [0, 0.5, 1]
        guard let gradient = CGGradient(colorsSpace: key.space, colors: [clear, key.shine, clear] as CFArray, locations: &locations) else { return nil }
        ctx.drawLinearGradient(gradient, start: .zero, end: key.vertical ? CGPoint(x: 0, y: size.height) : CGPoint(x: size.width, y: 0), options: [])
        return ctx.makeImage()
    }

    static func layout(_ band: LoomShimmerBandLayer, _ sweep: LoomShimmerSweep) {
        let frame = sweep.frame
        if band.frame != frame { band.frame = frame }
        guard band.sweep != sweep || band.animation(forKey: animationKey) == nil else { return }
        band.sweep = sweep
        band.removeAnimation(forKey: animationKey)
        let motion = sweep.motion
        let animation = motions.animation(
            for: motion,
            vertical: motion.vertical,
            travel: Double(motion.travel),
            duration: motion.duration,
            staticPeriod: motion.isStatic ? LoomShimmerMotion.staticPeriod : nil
        )
        band.add(animation, forKey: animationKey)
    }

    private static func nineSlice(radius: CGFloat, scale: CGFloat, space: CGColorSpace, draw: (CGContext, CGRect, CGFloat) -> Void) -> CGImage? {
        let r = radius * scale
        let c = Int(r.rounded(.up))
        let n = 2 * c + 1
        guard c > 0, c <= 512, let ctx = LoomRasterSpace.context(width: n, height: n, space: space) else { return nil }
        draw(ctx, CGRect(x: 0, y: 0, width: n, height: n), r)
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
}
