import LoomCore

final class WaveformLayer: LoomLayer {
    typealias Metrics = WaveformMetrics

    struct Drawing: Equatable {
        var peaks: [CGFloat] = []
        var metrics = Metrics()
        var outside: CGColor?
        var unplayed: CGColor?
        var played: CGColor?
        var trim: Range<CGFloat> = 0 ..< 0
        var progress: CGFloat = 0
        var size: CGSize = .zero
    }

    private(set) var drawing = Drawing()
    private var peaksSource: Value = .null
    private(set) var draws = 0
    private let playedClip = LoomPlainLayer.make()
    private let playedContent = WaveformPlayedLayer()
    private var playedDirty = true
    private var paths: (outside: CGPath, inside: CGPath)?

    override func commonInit() {
        super.commonInit()
        needsDisplayOnBoundsChange = true
        playedClip.masksToBounds = true
        playedClip.anchorPoint = .zero
        playedContent.anchorPoint = .zero
        playedClip.addSublayer(playedContent)
        addSublayer(playedClip)
    }

    func reset() {
        drawing = Drawing()
        peaksSource = .null
        contents = nil
        paths = nil
        playedDirty = true
        playedContent.contents = nil
        playedContent.inside = nil
        playedClip.isHidden = true
    }

    var playedWidth: CGFloat {
        WaveformProgress.playedWidth(progress: drawing.progress, trim: drawing.trim)
    }

    override func configure(_ e: Element, theme: LoomTheme) {
        let s = e.style
        var next = drawing
        if s.peaks != peaksSource {
            peaksSource = s.peaks
            next.peaks = (s.peaks.asList ?? []).map { CGFloat(max(0, min(1, $0.asDouble ?? 0))) }
        }
        next.metrics = Metrics(s.bars)
        next.unplayed = theme.color(s.foreground, default: "accent")
        next.outside = theme.colorOrNil(s.offTint) ?? next.unplayed
        next.played = theme.colorOrNil(s.tint) ?? next.unplayed
        next.trim = WaveformProgress.trim(min: s.minValue, max: s.maxValue)
        next.progress = CGFloat(s.progress ?? 0)
        next.size = bounds.size
        apply(next)
    }

    private func apply(_ next: Drawing) {
        var base = next
        base.progress = 0
        var current = drawing
        current.progress = 0
        let redraw = base != current
        drawing = next
        if redraw {
            paths = nil
            setNeedsDisplay()
            playedDirty = true
        }
        layoutPlayed()
    }

    private func layoutPlayed() {
        LoomLayerTransaction.begin(animated: false)
        let width = playedWidth
        playedClip.isHidden = width <= 0
        if width > 0, playedDirty {
            playedDirty = false
            playedContent.drawing = drawing
            playedContent.inside = currentPaths().inside
            playedContent.contentsScale = contentsScale
            playedContent.setNeedsDisplay()
        }
        let lo = drawing.trim.lowerBound.isFinite ? drawing.trim.lowerBound : 0
        playedClip.frame = CGRect(x: lo, y: 0, width: width, height: bounds.height)
        playedContent.frame = CGRect(x: -lo, y: 0, width: bounds.width, height: bounds.height)
        displayIfNeeded()
        if width > 0 { playedContent.displayIfNeeded() }
        LoomLayerTransaction.commit()
    }

    override func layoutSublayers() {
        super.layoutSublayers()
        if drawing.size != bounds.size {
            var next = drawing
            next.size = bounds.size
            apply(next)
        }
    }

    static func bars(_ d: Drawing, height: CGFloat, width: CGFloat) -> (outside: CGPath, inside: CGPath) {
        let outside = CGMutablePath()
        let inside = CGMutablePath()
        for bar in WaveformBars.layout(peaks: d.peaks, metrics: d.metrics, height: height, width: width, trim: d.trim) {
            let path = bar.inside ? inside : outside
            path.addRoundedRect(in: bar.rect, cornerWidth: bar.radius, cornerHeight: bar.radius)
        }
        return (outside, inside)
    }

    static func fill(_ ctx: CGContext, _ path: CGPath, _ color: CGColor?) {
        guard let color, !path.isEmpty else { return }
        ctx.setFillColor(color)
        ctx.addPath(path)
        ctx.fillPath()
    }

    private func currentPaths() -> (outside: CGPath, inside: CGPath) {
        if let paths { return paths }
        let built = WaveformLayer.bars(drawing, height: bounds.height, width: bounds.width)
        paths = built
        return built
    }

    override func draw(in ctx: CGContext) {
        draws += 1
        guard !drawing.peaks.isEmpty, bounds.width > 0, bounds.height > 0 else { return }
        orientWaveform(ctx)
        let paths = currentPaths()
        WaveformLayer.fill(ctx, paths.outside, drawing.outside)
        WaveformLayer.fill(ctx, paths.inside, drawing.unplayed)
    }
}
