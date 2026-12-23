import AppKit
import LoomCore
import LoomCoreAnimation
import LoomCoreAnimationCA

struct LoomStoryRingModel: Hashable {
    static let basicColors: [CGColor] = [LoomTheme.rgb(0x34C76F), LoomTheme.rgb(0x3DA1FD)]
    static let closeColors: [CGColor] = [LoomTheme.rgb(0x7CD636), LoomTheme.rgb(0x26B470)]
    static let liveColors: [CGColor] = [LoomTheme.rgb(0xFF3777), LoomTheme.rgb(0xFF2D55)]
    static let seenLight: [CGColor] = [LoomTheme.rgb(0xD8D8E1), LoomTheme.rgb(0xD8D8E1)]

    var count = 0
    var unseen = 0
    var active = false
    var close = false
    var live = false
    var rounded = false
    var colors = LoomStoryRingModel.basicColors
    var closeColors = LoomStoryRingModel.closeColors
    var liveColors = LoomStoryRingModel.liveColors
    var seen = LoomStoryRingModel.seenLight
    var lineWidth: CGFloat = 2
    var seenWidth: CGFloat = 1
    var spacing: CGFloat = 1
    var loading = false
    var loadingColors: [CGColor]?
    var upload: Float?

    init() {}

    init(_ v: Value, theme: LoomTheme) {
        seen = LoomStoryRingModel.defaultSeen(theme)
        guard case let .record(r) = v else { return }
        if let x = r["count"]?.asDouble, x.isFinite { count = Int(max(0, min(x, 1_000_000))) }
        if let x = r["unseen"]?.asDouble, x.isFinite { unseen = Int(max(0, min(x, Double(count)))) }
        active = r["active"].map { $0.isTruthy } ?? (unseen > 0)
        close = r["close"]?.isTruthy ?? false
        live = r["live"]?.isTruthy ?? false
        rounded = r["rounded"]?.isTruthy ?? false
        if let c = LoomStoryRingModel.colors(r["colors"], theme) { colors = c }
        if let c = LoomStoryRingModel.colors(r["closeColors"], theme) { closeColors = c }
        if let c = LoomStoryRingModel.colors(r["liveColors"], theme) { liveColors = c }
        if let c = LoomStoryRingModel.colors(r["seen"], theme) { seen = c }
        if let x = r["lineWidth"]?.asDouble, x.isFinite { lineWidth = max(0, CGFloat(x)) }
        if let x = r["seenWidth"]?.asDouble, x.isFinite { seenWidth = max(0, CGFloat(x)) }
        if let x = r["spacing"]?.asDouble, x.isFinite { spacing = max(0, min(1, CGFloat(x))) }
        loading = r["loading"]?.isTruthy ?? false
        loadingColors = LoomStoryRingModel.colors(r["loadingColors"], theme)
        if let x = r["upload"]?.asDouble, x.isFinite { upload = Float(x) }
    }

    static func defaultSeen(_ theme: LoomTheme) -> [CGColor] {
        guard theme.isDark else { return seenLight }
        let gray = theme.color(.token("secondary"), default: "secondary")
        let c = gray.copy(alpha: 0.5) ?? gray
        return [c, c]
    }

    static func colors(_ v: Value?, _ theme: LoomTheme) -> [CGColor]? {
        guard let v else { return nil }
        if let list = v.asList {
            let out = list.compactMap { ColorRef($0).flatMap(theme.colorOrNil) }
            return out.isEmpty ? nil : out
        }
        return ColorRef(v).flatMap(theme.colorOrNil).map { [$0, $0] }
    }

    var activeColors: [CGColor] {
        live ? liveColors : close ? closeColors : colors
    }

    var ringWidth: CGFloat {
        active ? lineWidth : seenWidth
    }

    var segmented: Bool {
        let gap = 3 * spacing
        return !live && count > 1 && gap >= 2 && count < 50 && !rounded
    }

    var showsProgress: Bool {
        loading || upload != nil
    }

    var progressColors: [CGColor] {
        if upload != nil { return colors }
        if let loadingColors { return loadingColors }
        if active { return close ? LoomStoryRingModel.closeColors : LoomStoryRingModel.basicColors }
        return seen
    }

    var progressWidth: CGFloat {
        upload != nil || active ? lineWidth : seenWidth
    }

    var progressValue: Float? {
        upload.map { max(0.028, min(1, $0)) }
    }

    var drawing: LoomStoryRingModel {
        var d = self
        d.loading = false
        d.loadingColors = nil
        d.upload = nil
        return d
    }

    static func gradient(_ colors: [CGColor]) -> CGGradient? {
        guard !colors.isEmpty else { return nil }
        let space = CGColorSpaceCreateDeviceRGB()
        if colors.count == 2 {
            var locations: [CGFloat] = [0, 1]
            return CGGradient(colorsSpace: space, colors: colors as CFArray, locations: &locations)
        }
        return CGGradient(colorsSpace: space, colors: (colors.count == 1 ? [colors[0], colors[0]] : colors) as CFArray, locations: nil)
    }

    func segments(size: CGSize) -> (seen: CGPath, unseen: CGPath)? {
        guard segmented else { return nil }
        let lineWidth = ringWidth
        let gap = 3 * spacing
        let diameter = size.width
        let center = CGPoint(x: size.width * 0.5, y: size.height * 0.5)
        let radius = (diameter - lineWidth) * 0.5
        guard radius > 0 else { return nil }
        let angularSpacing = gap / radius
        let circleLength = CGFloat.pi * 2 * radius
        let segmentLength = (circleLength - gap * CGFloat(count)) / CGFloat(count)
        let segmentAngle = segmentLength / radius
        guard segmentLength >= 1 else { return nil }
        func arcs(_ range: Range<Int>) -> CGPath {
            let path = CGMutablePath()
            for i in range {
                let start = CGFloat(i) * (angularSpacing + segmentAngle) - CGFloat.pi * 0.5 + angularSpacing * 0.5
                path.move(to: CGPoint(x: center.x + cos(start) * radius, y: center.y + sin(start) * radius))
                path.addArc(center: center, radius: radius, startAngle: start, endAngle: start + segmentAngle, clockwise: false)
            }
            return path
        }
        return (arcs(0 ..< count - unseen), arcs(count - unseen ..< count))
    }

    func outline(size: CGSize) -> CGPath {
        let lineWidth = ringWidth
        let diameter = size.width
        let rect = CGRect(origin: CGPoint(x: size.width * 0.5 - diameter * 0.5, y: size.height * 0.5 - diameter * 0.5), size: size).insetBy(dx: lineWidth * 0.5, dy: lineWidth * 0.5)
        if rounded {
            let corner = min(floor(diameter * 0.33), min(rect.width, rect.height) / 2)
            return CGPath(roundedRect: rect, cornerWidth: max(0, corner), cornerHeight: max(0, corner), transform: nil)
        }
        return CGPath(ellipseIn: rect, transform: nil)
    }

    func draw(in ctx: CGContext, size: CGSize) {
        guard size.width > 0, size.height > 0 else { return }
        let lineWidth = ringWidth
        ctx.setLineWidth(lineWidth)
        ctx.setLineCap(.round)
        let start = CGPoint(x: 0, y: 0), end = CGPoint(x: 0, y: size.height)
        if let parts = segments(size: size) {
            let passes: [(CGPath, [CGColor])] = [
                (parts.seen, seen),
                (parts.unseen, activeColors),
            ] + (unseen > 0 ? [(parts.seen, activeColors.map { $0.copy(alpha: 1 - spacing) ?? $0 })] : [])
            for (path, colors) in passes where !path.isEmpty {
                ctx.saveGState()
                ctx.addPath(path)
                ctx.replacePathWithStrokedPath()
                ctx.clip()
                if let g = LoomStoryRingModel.gradient(colors) {
                    ctx.drawLinearGradient(g, start: start, end: end, options: [])
                }
                ctx.restoreGState()
            }
            return
        }
        ctx.saveGState()
        ctx.addPath(outline(size: size))
        ctx.replacePathWithStrokedPath()
        ctx.clip()
        if let g = LoomStoryRingModel.gradient(live || active ? activeColors : seen) {
            ctx.drawLinearGradient(g, start: start, end: end, options: [])
        }
        ctx.restoreGState()
    }
}

struct LoomStoryRingImage: Hashable {
    static let cache = LoomImageCache<LoomStoryRingImage>(byteLimit: 2 << 20, countLimit: 128)

    let model: LoomStoryRingModel
    let size: CGSize
    let scale: CGFloat
    let space: CGColorSpace

    func image() -> CGImage? {
        if let hit = Self.cache.get(self) { return hit }
        let drawn = draw()
        Self.cache.set(self, drawn)
        return drawn
    }

    private func draw() -> CGImage? {
        guard let (width, height) = LoomRuntimeLimits.bitmap(width: size.width, height: size.height, scale: scale, rounding: .toNearestOrAwayFromZero),
              let context = LoomRasterSpace.context(width: width, height: height, space: space) else { return nil }
        context.translateBy(x: 0, y: size.height * scale)
        context.scaleBy(x: scale, y: -scale)
        model.draw(in: context, size: size)
        return context.makeImage()
    }
}

private final class StoryRingImageLayer: CALayer {
    override init() {
        super.init()
        anchorPoint = .zero
    }

    override init(layer: Any) {
        super.init(layer: layer)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func action(forKey event: String) -> CAAction? { NSNull() }
}

final class StoryRingLayer: LoomLayer {
    static let fadeKey = "storyRingOpacity"
    private let ring = StoryRingImageLayer()
    #if (DEBUG || LOOM_BENCH) && os(macOS)
    weak var gpuiView: LoomView?
    private var colorLayer: CALayer?

    #else
    private var colorLayer: LoomCAGradient?
    #endif

    override var rasterSpace: CGColorSpace {
        didSet {
            if rasterSpace !== oldValue, let model { showRing(model.drawing) }
        }
    }

    private static let dashLength = 0.0333
    private static let copies = LoomReplication(count: 30, rotation: -.pi / 2, step: 2 * .pi * dashLength, delay: 0.025)
    private static let spin = LoomScalarTrack(.rotation, .tween(0, 2 * .pi), duration: 2, repeats: true)
    private static let sweep = LoomScalarTrack(.rotation, .tween(-.pi / 2, 1.5 * .pi), duration: 4, repeats: true)
    private static let trim = LoomScalarTrack(.strokeStart, .keyframes([
        .init(0, 0), .init(0.45, dashLength), .init(0.55, dashLength), .init(1, 0)
    ]), duration: 2.5, repeats: true)
    private(set) var model: LoomStoryRingModel?
    private var shown: LoomStoryRingImage?
    private(set) var draws = 0

    override func commonInit() {
        super.commonInit()
        masksToBounds = false
        addSublayer(ring)
    }

    var showsProgress: Bool { colorLayer != nil }

    var ringLayer: CALayer { ring }

    func reset() {
        model = nil
        shown = nil
        ring.contents = nil
        ring.opacity = 1
        ring.removeAllAnimations()
        colorLayer?.removeFromSuperlayer()
        colorLayer = nil
    }

    override func configure(_ e: Element, theme: LoomTheme) {
        apply(LoomStoryRingModel(e.style.storyRing, theme: theme))
    }

    override func layoutSublayers() {
        super.layoutSublayers()
        if let model, ring.frame.size != bounds.size {
            layoutRing(model, previous: model, animated: false)
        }
    }

    func apply(_ next: LoomStoryRingModel) {
        let animated = model != nil
        let previous = model
        model = next
        layoutRing(next, previous: previous, animated: animated && previous?.upload != nil && next.upload != nil && previous?.upload != next.upload && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
        if previous?.showsProgress != next.showsProgress {
            fade(next.showsProgress, animated: animated)
        }
    }

    private func layoutRing(_ m: LoomStoryRingModel, previous: LoomStoryRingModel?, animated: Bool) {
        showRing(m.drawing)
        guard m.showsProgress else { return }
        let frame = CGRect(x: 0, y: 0, width: bounds.width, height: bounds.width)
        let inset = m.lineWidth * 0.5
        let stroke = LoomEllipseStroke(rect: frame.insetBy(dx: inset, dy: inset), width: m.progressWidth)
        let loading = m.upload == nil
        let mask = LoomStrokeLayer(bounds: frame, stroke: stroke, end: m.progressValue.map(Double.init) ?? Self.dashLength, replicas: loading ? Self.copies : nil)
        #if (DEBUG || LOOM_BENCH) && os(macOS)
        if LoomGPUIOverlay.enabled {
            let overlay = colorLayer as? LoomGPUIOverlay ?? LoomGPUIOverlay()
            if colorLayer == nil {
                overlay.opacity = 0
                colorLayer = overlay
                addSublayer(overlay)
            }
            overlay.apply(mask, paint: .init(start: .zero, end: .init(x: 0, y: 1), colors: m.progressColors),
                          scale: contentsScale, rotation: loading ? Self.sweep : Self.spin,
                          trim: loading ? Self.trim : nil, animated: animated, view: gpuiView)
            return
        }
        let current = colorLayer as? LoomCAGradient
        let replaced = current == nil ? colorLayer : nil
        defer { replaced?.removeFromSuperlayer() }
        let opacity = replaced?.opacity ?? 0
        #else
        let current = colorLayer
        let opacity: Float = 0
        #endif
        let colorLayer: LoomCAGradient
        if let current {
            colorLayer = current
            if previous?.progressColors != m.progressColors {
                colorLayer.colors = m.progressColors
            }
        } else {
            colorLayer = LoomCAGradient()
            colorLayer.anchorPoint = .zero
            colorLayer.opacity = opacity
            colorLayer.apply(.init(start: .zero, end: .init(x: 0, y: 1), colors: m.progressColors))
            self.colorLayer = colorLayer
            addSublayer(colorLayer)
        }
        let transaction = LoomFrameCommit.transaction
        colorLayer.apply(mask, in: transaction, transition: animated ? 0.3 : nil)
        colorLayer.animateMask(loading ? Self.sweep : Self.spin, trim: loading ? Self.trim : nil, in: transaction)
    }

    private func showRing(_ drawing: LoomStoryRingModel) {
        if ring.frame != bounds { ring.frame = bounds }
        let next = LoomStoryRingImage(model: drawing, size: bounds.size, scale: contentsScale, space: rasterSpace)
        guard shown != next else { return }
        shown = next
        ring.contentsScale = contentsScale
        ring.contents = next.image()
        draws += 1
    }

    private func fade(_ shows: Bool, animated: Bool) {
        let ringTarget: Float = shows ? 0 : 1
        animateOpacity(ring, to: ringTarget, animated: animated)
        if shows {
            if let colorLayer { animateOpacity(colorLayer, to: 1, animated: animated) }
        } else if let colorLayer {
            self.colorLayer = nil
            if animated {
                animateOpacity(colorLayer, to: 0, animated: true, removing: true)
            } else {
                colorLayer.removeFromSuperlayer()
            }
        }
    }

    private func animateOpacity(_ layer: CALayer, to value: Float, animated: Bool, removing: Bool = false) {
        let from = layer.presentation()?.opacity ?? layer.opacity
        layer.opacity = value
        guard animated, from != value else {
            if removing { layer.removeFromSuperlayer() }
            return
        }
        let transaction = LoomFrameCommit.transaction
        let track = LoomScalarTrack(.opacity, .tween(Double(from), Double(value)), duration: 0.2, curve: .easeOut)
        let remove: () -> Void = { [weak layer] in layer?.removeFromSuperlayer() }
        guard removing, LoomFrameCommit.defers else {
            return transaction.animate(track, on: layer, key: Self.fadeKey, completion: removing ? remove : nil)
        }
        transaction.animate(track, on: layer, key: Self.fadeKey)
        if !LoomFrameCommit.afterAnimations(on: layer, keys: [Self.fadeKey], remove) { remove() }
    }
}
