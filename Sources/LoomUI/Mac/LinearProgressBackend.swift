import AppKit
import LoomCore

final class LoomLinearLayer: CALayer {
    var appliedFrame = CGRect(x: 0, y: 0, width: -1, height: -1)
    var appliedRadius: CGFloat = 0

    override func setNeedsLayout() {}
}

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
    private var playback: LoomLinearOptions.Playback?
    private var progress: CGFloat = 0
    private var containerWidth: CGFloat = -1
    var scrubbing: CGFloat?
    var now: () -> CFTimeInterval = { CACurrentMediaTime() }

    private var run = LoomLinearPlayback()

    static func plain() -> LoomLinearLayer {
        let l = LoomLinearLayer()
        l.anchorPoint = .zero
        l.delegate = LoomActionlessDelegate.shared
        l.appliedFrame = CGRect(origin: l.position, size: l.bounds.size)
        return l
    }

    static func track() -> LoomLinearLayer {
        let l = plain()
        l.edgeAntialiasingMask = []
        l.masksToBounds = true
        l.isOpaque = true
        l.loomContinuousCorners = true
        return l
    }

    init() {
        container.masksToBounds = true
        container.loomContinuousCorners = true
        container.addSublayer(fetchingLayer)
        previewLayer.isHidden = true
        container.addSublayer(previewLayer)
        container.addSublayer(progressLayer)
    }

    var current: CGFloat { scrubbing ?? progress }

    func attach(to host: CALayer) {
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
        playback = nil
        laidOut = false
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
    private var laidOut = false
    private var laidBounds = CGRect.zero
    private var laidScale: CGFloat = 0
    private var laidValue: CGFloat = 0
    private var laidHeight: CGFloat = 0
    private var laidInsets = Insets()
    private var laidPlayback = false
    private var laidContainer = CGRect.zero
    private var playbackPending = false

    private static func set(_ l: LoomLinearLayer, _ frame: CGRect) {
        let old = l.appliedFrame
        if old == frame { return }
        l.appliedFrame = frame
        if old.origin != frame.origin { l.position = frame.origin }
        if old.size != frame.size { l.bounds = CGRect(origin: .zero, size: frame.size) }
    }

    private static func set(_ l: LoomLinearLayer, radius: CGFloat) {
        if l.appliedRadius != radius {
            l.appliedRadius = radius
            l.cornerRadius = radius
        }
    }

    func acceptsMotion(linear: Value) -> Bool { paintedValid && linear == optionsSource }

    func motion(playback v: Value, fraction: CGFloat, lineWidth: CGFloat, bounds: CGRect, scale: CGFloat, curve: LoomCurve?) {
        updatePlayback(v)
        geometry.height = lineWidth
        let previous = progress
        progress = fraction.isNaN ? 1 : fraction
        layout(bounds: bounds, scale: scale, animateFrom: curve != nil && playback == nil && scrubbing == nil ? previous : nil, curve: curve)
    }

    private func updatePlayback(_ v: Value) {
        let next = LoomLinearOptions.playback(v)
        guard next != playback else { return }
        if (next == nil) != (playback == nil) { laidOut = false } else { playbackPending = true }
        playback = next
    }

    func configure(_ s: Style, theme: LoomTheme, fraction: CGFloat, lineWidth: CGFloat, bounds: CGRect, scale: CGFloat, curve: LoomCurve?, images: ((String) -> CGImage?)?) {
        if s.linear != optionsSource {
            geometry.options = LoomLinearOptions(s.linear)
            optionsSource = s.linear
            laidOut = false
        }
        updatePlayback(s.playback)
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
            laidOut = false
            if !geometry.options.scrubber.isEmpty, let image = images?(geometry.options.scrubber) {
                hasScrubber = true
                scrubber.isHidden = false
                scrubber.contents = image
                scrubber.contentsScale = scale
                scrubber.bounds = CGRect(x: 0, y: 0, width: CGFloat(image.width) / max(1, scale), height: CGFloat(image.height) / max(1, scale))
                scrubber.appliedFrame.size = scrubber.bounds.size
            } else {
                hasScrubber = false
                scrubber.isHidden = true
                scrubber.contents = nil
            }
        }
        layout(bounds: bounds, scale: scale, animateFrom: curve != nil && playback == nil && scrubbing == nil ? previous : nil, curve: curve)
    }

    func layout(bounds: CGRect, scale: CGFloat, animateFrom: CGFloat? = nil, curve: LoomCurve? = nil) {
        let value = current
        if animateFrom == nil, laidOut, laidBounds == bounds, laidScale == scale, laidHeight == geometry.height, laidInsets == geometry.insets {
            if laidValue == value, !playbackPending { return }
            if laidPlayback, let playback, scrubbing == nil, geometry.keepsPlaybackLayout(from: laidValue, to: value) {
                laidValue = value
                playbackPending = false
                applyPlayback(playback, container: laidContainer)
                return
            }
        }
        playbackPending = false
        laidPlayback = false
        laidOut = true
        laidBounds = bounds
        laidScale = scale
        laidValue = value
        laidHeight = geometry.height
        laidInsets = geometry.insets
        let c = geometry.container(in: bounds, scale: scale)
        if c.width != containerWidth {
            run = LoomLinearPlayback()
            for l in [progressLayer, fetchingLayer] + rangeLayers { l.removeAnimation(forKey: LoomLinearBar.widthKey) }
            scrubber.removeAnimation(forKey: LoomLinearBar.positionKey)
            containerWidth = c.width
        }
        LoomLinearBar.set(container, c)
        LoomLinearBar.set(container, radius: geometry.radius)
        LoomLinearBar.set(fetchingLayer, geometry.fetching(in: c, scale: scale))
        LoomLinearBar.set(fetchingLayer, radius: geometry.radius)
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
                LoomLinearBar.set(l, geometry.frame(of: r, in: c, scale: scale))
                LoomLinearBar.set(l, radius: geometry.radius)
            }
        }
        if let preview = geometry.preview(at: value, in: c, scale: scale) {
            LoomLinearBar.set(previewLayer, preview.frame)
            if previewLayer.isHidden != preview.hidden { previewLayer.isHidden = preview.hidden }
        } else if !previewLayer.isHidden {
            previewLayer.isHidden = true
        }
        LoomLinearBar.set(progressLayer, radius: geometry.progressRadius)
        let progressFrame = geometry.progress(at: value, in: c, scale: scale)
        let width = progressFrame.width
        let scrubberFrame = geometry.scrubber(size: scrubber.bounds.size, progressWidth: width, in: c, bounds: bounds, scale: scale)
        if let playback, scrubbing == nil {
            laidPlayback = true
            laidContainer = c
            LoomLinearBar.set(progressLayer, CGRect(x: 0, y: 0, width: c.width, height: geometry.height))
            if hasScrubber { LoomLinearBar.set(scrubber, CGRect(origin: CGPoint(x: c.maxX - scrubber.bounds.width / 2, y: scrubberFrame.minY), size: scrubber.bounds.size)) }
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
        LoomLinearBar.set(progressLayer, progressFrame)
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
        LoomLinearBar.set(scrubber, scrubberFrame)
        if let curve, animateFrom != nil, fromOrigin != scrubber.position {
            let a = CABasicAnimation(keyPath: "position")
            a.fromValue = NSValue(point: fromOrigin)
            a.toValue = NSValue(point: scrubber.position)
            a.duration = 0.2
            a.timingFunction = curve.timingFunctionOrLinear
            scrubber.add(a, forKey: LoomLinearBar.positionKey)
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
            progressLayer.add(LoomLinearBar.playback("bounds.size.width", from: NSNumber(value: 0), to: NSNumber(value: Double(c.width)), p), forKey: LoomLinearBar.widthKey)
            widthAnimated = true
            if hasScrubber {
                let y = scrubber.frame.minY
                positionAnimated = true
                scrubber.add(LoomLinearBar.playback("position", from: NSValue(point: CGPoint(x: c.minX - scrubber.bounds.width / 2, y: y)), to: NSValue(point: CGPoint(x: c.maxX - scrubber.bounds.width / 2, y: y)), p), forKey: LoomLinearBar.positionKey)
            }
        }
    }

    func revive() {
        guard run.isPlaying, let source = run.source else { return }
        applyPlayback(source, container: laidContainer)
    }

    static func playback(_ keyPath: String, from: Any, to: Any, _ p: LoomLinearOptions.Playback) -> CABasicAnimation {
        let a = CABasicAnimation(keyPath: keyPath)
        a.fromValue = from
        a.toValue = to
        a.duration = p.duration
        a.fillMode = .both
        a.speed = p.speed
        a.timeOffset = p.offset
        a.isAdditive = false
        if let begin = p.begin { a.beginTime = begin }
        return a
    }

    var isPlaying: Bool { run.isPlaying }
    var live: Bool { geometry.options.live }

    func scrub(_ f: CGFloat?, bounds: CGRect, scale: CGFloat) {
        scrubbing = f
        laidOut = false
        progressLayer.removeAllAnimations()
        scrubber.removeAllAnimations()
        run = LoomLinearPlayback()
        layout(bounds: bounds, scale: scale)
    }
}

extension LoomCurve {
    var timingFunctionOrLinear: CAMediaTimingFunction {
        if case let .timing(name) = kind { return timingFunction(name) }
        if case let .bezier(x1, y1, x2, y2) = kind { return CAMediaTimingFunction(controlPoints: Float(x1), Float(y1), Float(x2), Float(y2)) }
        return CAMediaTimingFunction(name: .linear)
    }
}
