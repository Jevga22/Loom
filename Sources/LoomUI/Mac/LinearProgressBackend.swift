import LoomCore
import LoomCoreAnimationCA

final class LoomLinearBar {
    static let widthKey = "trackWidth" as NSString as String
    static let positionKey = "position" as NSString as String

    let container = LoomLinearBar.plain()
    private let fetchingLayer = LoomLinearBar.track()
    private let previewLayer = LoomLinearBar.track()
    private let progressLayer = LoomLinearBar.track()
    private var rangeLayers: [LoomLinearLayer] = []
    private let scrubber = LoomLinearBar.plain()
    private var hasScrubber = false
    private var geometry = LoomLinearGeometry()
    private var optionsSource: Value = .null
    private var progress: CGFloat = 0
    private var containerWidth: CGFloat = -1
    var scrubbing: CGFloat?
    var now: () -> Double = { LoomLinearLayer.time() }

    private var run = LoomLinearPlayback()

    static func plain() -> LoomLinearLayer { .plain(delegate: LoomActionlessDelegate.shared) }
    static func track() -> LoomLinearLayer { .track(delegate: LoomActionlessDelegate.shared) }

    init() {
        container.masksToBounds = true
        container.loomContinuousCorners = true
        container.addSublayer(fetchingLayer)
        previewLayer.isHidden = true
        container.addSublayer(previewLayer)
        container.addSublayer(progressLayer)
    }

    var current: CGFloat { scrubbing ?? progress }

    func attach(to host: LoomLayer) {
        guard container.superlayer !== host else { return }
        host.addSublayer(container)
        host.addSublayer(scrubber)
    }

    func detach() {
        container.removeFromSuperlayer()
        scrubber.removeFromSuperlayer()
        reset()
    }

    func reset() {
        for l in [progressLayer, fetchingLayer, scrubber] + rangeLayers { l.removeAllAnimations() }
        run = LoomLinearPlayback()
        scrubbing = nil
        containerWidth = -1
        optionsSource = .null
        state = LoomLinearLayout()
        painted = Paint()
        paintedValid = false
        widthAnimated = false
        positionAnimated = false
        scrubberName = ""
    }

    func fraction(atX x: CGFloat, bounds: CGRect, scale: CGFloat) -> CGFloat {
        geometry.fraction(atX: x, bounds: bounds, scale: scale)
    }

    func scrubFraction(atX x: CGFloat, bounds: CGRect, scale: CGFloat) -> Double {
        geometry.scrubFraction(atX: x, bounds: bounds, scale: scale)
    }

    private struct Paint: Equatable {
        var progress: CGColor?
        var container: CGColor?
        var fetching: CGColor?
        var preview: CGColor?
    }
    private var painted = Paint()
    private var paintedValid = false
    private var paintedTint: ColorRef?
    private var paintedBackground: ColorRef?
    private var paintedFetching: Value = .null
    private var paintedPreview: Value = .null
    private var widthAnimated = false
    private var positionAnimated = false
    private var scrubberName = ""
    private var state = LoomLinearLayout()
    private var laidContainer = CGRect.zero

    func acceptsMotion(linear: Value) -> Bool { paintedValid && linear == optionsSource }

    func motion(playback v: Value, fraction: CGFloat, lineWidth: CGFloat, bounds: CGRect, scale: CGFloat, curve: LoomCurve?) {
        state.play(LoomLinearOptions.playback(v))
        geometry.height = lineWidth
        let previous = progress
        progress = fraction.isNaN ? 1 : fraction
        layout(bounds: bounds, scale: scale, animateFrom: curve != nil && state.playback == nil && scrubbing == nil ? previous : nil, curve: curve)
    }

    func configure(_ s: Style, theme: LoomTheme, fraction: CGFloat, lineWidth: CGFloat, bounds: CGRect, scale: CGFloat, curve: LoomCurve?, images: ((String) -> CGImage?)?) {
        if s.linear != optionsSource {
            geometry.options = LoomLinearOptions(s.linear)
            optionsSource = s.linear
            state.invalidate()
        }
        state.play(LoomLinearOptions.playback(s.playback))
        geometry.height = lineWidth
        if geometry.insets != s.padding { geometry.insets = s.padding }
        let previous = progress
        progress = fraction.isNaN ? 1 : fraction
        if paintedValid, paintedTint == s.tint, paintedBackground == s.background, paintedFetching == geometry.options.fetchingColor, paintedPreview == geometry.options.previewColor {
        } else {
            paintedValid = true
            paintedTint = s.tint
            paintedBackground = s.background
            paintedFetching = geometry.options.fetchingColor
            paintedPreview = geometry.options.previewColor
            let paint = Paint(progress: theme.color(s.tint, default: "accent"), container: theme.colorOrNil(s.background), fetching: theme.color(ColorRef(geometry.options.fetchingColor), default: "disabledTrack"), preview: theme.colorOrNil(ColorRef(geometry.options.previewColor)))
            painted = paint
            progressLayer.backgroundColor = paint.progress
            container.backgroundColor = paint.container
            fetchingLayer.backgroundColor = paint.fetching
            for l in rangeLayers { l.backgroundColor = paint.fetching }
            previewLayer.backgroundColor = paint.preview
        }
        if geometry.options.scrubber != scrubberName || (hasScrubber && scrubber.contentsScale != scale) {
            scrubberName = geometry.options.scrubber
            state.invalidate()
            if !geometry.options.scrubber.isEmpty, let image = images?(geometry.options.scrubber) {
                hasScrubber = true
                scrubber.isHidden = false
                scrubber.show(image, scale: scale)
            } else {
                hasScrubber = false
                scrubber.isHidden = true
                scrubber.contents = nil
            }
        }
        layout(bounds: bounds, scale: scale, animateFrom: curve != nil && state.playback == nil && scrubbing == nil ? previous : nil, curve: curve)
    }

    func layout(bounds: CGRect, scale: CGFloat, animateFrom: CGFloat? = nil, curve: LoomCurve? = nil) {
        let value = current
        switch state.step(to: value, geometry: geometry, bounds: bounds, scale: scale, scrubbing: scrubbing != nil, animated: animateFrom != nil) {
        case .keep: return
        case .follow:
            if let playback = state.playback { applyPlayback(playback, container: laidContainer) }
            return
        case .place: break
        }
        let c = geometry.container(in: bounds, scale: scale)
        if c.width != containerWidth {
            run = LoomLinearPlayback()
            for l in [progressLayer, fetchingLayer] + rangeLayers { l.removeAnimation(forKey: LoomLinearBar.widthKey) }
            scrubber.removeAnimation(forKey: LoomLinearBar.positionKey)
            containerWidth = c.width
        }
        container.place(c)
        container.round(geometry.radius)
        fetchingLayer.place(geometry.fetching(in: c, scale: scale))
        fetchingLayer.round(geometry.radius)
        if !geometry.options.ranges.isEmpty || !rangeLayers.isEmpty {
            let visible = geometry.visibleRanges(at: value)
            while rangeLayers.count > visible.count { rangeLayers.removeLast().removeFromSuperlayer() }
            while rangeLayers.count < visible.count {
                let l = LoomLinearBar.track()
                l.backgroundColor = painted.fetching
                container.insertSublayer(l, below: previewLayer)
                rangeLayers.append(l)
            }
            for (l, r) in zip(rangeLayers, visible) {
                l.place(geometry.frame(of: r, in: c, scale: scale))
                l.round(geometry.radius)
            }
        }
        if let preview = geometry.preview(at: value, in: c, scale: scale) {
            previewLayer.place(preview.frame)
            if previewLayer.isHidden != preview.hidden { previewLayer.isHidden = preview.hidden }
        } else if !previewLayer.isHidden {
            previewLayer.isHidden = true
        }
        progressLayer.round(geometry.progressRadius)
        let progressFrame = geometry.progress(at: value, in: c, scale: scale)
        let width = progressFrame.width
        let scrubberFrame = geometry.scrubber(size: scrubber.bounds.size, progressWidth: width, in: c, bounds: bounds, scale: scale)
        if let playback = state.playback, scrubbing == nil {
            laidContainer = c
            progressLayer.place(CGRect(x: 0, y: 0, width: c.width, height: geometry.height))
            if hasScrubber { scrubber.place(CGRect(origin: CGPoint(x: c.maxX - scrubber.bounds.width / 2, y: scrubberFrame.minY), size: scrubber.bounds.size)) }
            applyPlayback(playback, container: c)
            return
        }
        if run.source != nil {
            run = LoomLinearPlayback()
            progressLayer.removeAllAnimations()
            scrubber.removeAllAnimations()
        }
        let animating = widthAnimated && progressLayer.animation(forKey: LoomLinearBar.widthKey) != nil
        if !animating { widthAnimated = false }
        let fromWidth = animating ? (progressLayer.presentation()?.bounds.width ?? progressLayer.bounds.width) : progressLayer.bounds.width
        progressLayer.place(progressFrame)
        if let curve, animateFrom != nil, abs(fromWidth - width) > CGFloat.ulpOfOne {
            progressLayer.add(curve.animation(keyPath: "bounds.size.width", from: NSNumber(value: Double(fromWidth)), to: NSNumber(value: Double(width))), forKey: LoomLinearBar.widthKey)
            widthAnimated = true
        } else if animateFrom == nil, animating {
            progressLayer.removeAnimation(forKey: LoomLinearBar.widthKey)
        }
        guard hasScrubber else { return }
        let moving = positionAnimated && scrubber.animation(forKey: LoomLinearBar.positionKey) != nil
        if !moving { positionAnimated = false }
        let fromOrigin = moving ? (scrubber.presentation()?.position ?? scrubber.position) : scrubber.position
        scrubber.place(scrubberFrame)
        if let curve, animateFrom != nil, fromOrigin != scrubber.position {
            scrubber.slide(from: fromOrigin, curve: curve, key: LoomLinearBar.positionKey)
            positionAnimated = true
        } else if animateFrom == nil, moving {
            scrubber.removeAnimation(forKey: LoomLinearBar.positionKey)
        }
    }

    private func runAttached(at t: Double) -> Bool {
        guard run.isRunning(at: t), widthAnimated, !hasScrubber || positionAnimated else { return false }
        return progressLayer.animation(forKey: LoomLinearBar.widthKey) != nil && (!hasScrubber || scrubber.animation(forKey: LoomLinearBar.positionKey) != nil)
    }

    private func applyPlayback(_ p: LoomLinearOptions.Playback, container c: CGRect) {
        let t = now()
        switch run.apply(p, at: t, width: c.width, scrubber: scrubber.appliedFrame, attached: runAttached(at: t)) {
        case .keep:
            return
        case .finish:
            if widthAnimated {
                progressLayer.removeAnimation(forKey: LoomLinearBar.widthKey)
                widthAnimated = false
            }
            if positionAnimated {
                scrubber.removeAnimation(forKey: LoomLinearBar.positionKey)
                positionAnimated = false
            }
        case let .start(p):
            play(p, on: progressLayer, "bounds.size.width", from: NSNumber(value: 0), to: NSNumber(value: Double(c.width)), key: LoomLinearBar.widthKey)
            widthAnimated = true
            if hasScrubber {
                let y = scrubber.frame.minY
                positionAnimated = true
                play(p, on: scrubber, "position", from: NSValue(point: CGPoint(x: c.minX - scrubber.bounds.width / 2, y: y)), to: NSValue(point: CGPoint(x: c.maxX - scrubber.bounds.width / 2, y: y)), key: LoomLinearBar.positionKey)
            }
        }
    }

    func revive() {
        guard run.isPlaying, let source = run.source else { return }
        applyPlayback(source, container: laidContainer)
    }

    private func play(_ p: LoomLinearOptions.Playback, on layer: LoomLinearLayer, _ keyPath: String, from: Any, to: Any, key: String) {
        layer.play(keyPath, from: from, to: to, duration: p.duration, begin: p.begin, offset: p.offset, speed: p.speed, key: key)
    }

    var isPlaying: Bool { run.isPlaying }
    var live: Bool { geometry.options.live }

    func scrub(_ f: CGFloat?, bounds: CGRect, scale: CGFloat) {
        scrubbing = f
        state.invalidate()
        progressLayer.removeAllAnimations()
        scrubber.removeAllAnimations()
        run = LoomLinearPlayback()
        layout(bounds: bounds, scale: scale)
    }
}
