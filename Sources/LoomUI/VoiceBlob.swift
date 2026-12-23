import AppKit
import LoomCore

@_spi(LoomBench) public enum SnapshotReplay {
    static var time: Double?
    static var pending: [(Double, () -> Void)] = []

    private static var savedRandom = VoiceBlobShape.random
    private static var savedClock = ScrollLayer.indicatorClock
    private static var savedSchedule = ScrollLayer.scheduleIndicatorWork

    public static func begin(_ seed: UInt64) {
        savedRandom = VoiceBlobShape.random
        savedClock = ScrollLayer.indicatorClock
        savedSchedule = ScrollLayer.scheduleIndicatorWork
        ScrollLayer.indicatorClock = { time ?? CACurrentMediaTime() }
        ScrollLayer.scheduleIndicatorWork = { delay, work in
            pending.append(((time ?? 0) + delay, work))
        }
        pending.removeAll()
        time = 0
        VoiceBlobShape.random = LoomVoiceBlobRandom(seed: seed)
    }

    public static func advance(_ now: Double) {
        time = now
        while let i = pending.indices.min(by: { pending[$0].0 < pending[$1].0 }), pending[i].0 <= now {
            pending.remove(at: i).1()
        }
    }

    public static func end() {
        ScrollLayer.indicatorClock = savedClock
        ScrollLayer.scheduleIndicatorWork = savedSchedule
        VoiceBlobShape.random = savedRandom
        time = nil
        pending.removeAll()
    }
}

final class VoiceBlobShape {
    static var random = LoomVoiceBlobRandom()
    static let noActions: [String: CAAction] = ["position": NSNull(), "bounds": NSNull(), "path": NSNull(), "transform": NSNull(), "fillColor": NSNull(), "hidden": NSNull(), "onOrderIn": NSNull(), "onOrderOut": NSNull(), "sublayers": NSNull()]
    static let morphKey = "blobMorph"
    static let levelKey = "blobLevel"
    static let morphSegments = 4
    static let easeOut = CAMediaTimingFunction(name: .easeOut)
    static let linear = CAMediaTimingFunction(name: .linear)

    let container = CALayer()
    let shape = CAShapeLayer()
    var morph: LoomVoiceBlobMorph
    var config: LoomVoiceBlobConfig { morph.config }
    var generation = 0

    init(_ config: LoomVoiceBlobConfig) {
        morph = LoomVoiceBlobMorph(config)
        container.anchorPoint = .zero
        container.actions = VoiceBlobShape.noActions
        shape.actions = VoiceBlobShape.noActions
        shape.strokeColor = nil
        shape.transform = CATransform3DMakeScale(config.minScale, config.minScale, 1)
        container.addSublayer(shape)
    }

    func layout(_ bounds: CGRect) {
        container.frame = bounds
        shape.position = CGPoint(x: bounds.midX, y: bounds.midY)
        if config.isCircle {
            let half = bounds.width * 0.5
            shape.path = CGPath(roundedRect: bounds.offsetBy(dx: -half, dy: -half), cornerWidth: half, cornerHeight: half, transform: nil)
        }
        morph.size = bounds.size
    }

    static func path(_ points: [CGPoint]) -> CGPath {
        let outline = LoomVoiceBlobGeometry.outline(points)
        let path = CGMutablePath()
        path.move(to: outline.start)
        for curve in outline.curves { path.addCurve(to: curve.end, control1: curve.control1, control2: curve.control2) }
        path.closeSubpath()
        return path
    }

    func start(_ now: CFTimeInterval) {
        guard morph.start(at: now, random: &VoiceBlobShape.random) else { return }
        playCycle(immediate: true)
    }

    func stop(_ now: CFTimeInterval) {
        guard !config.isCircle else { return }
        generation += 1
        morph.stop(at: now)
        if let points = morph.from { shape.path = VoiceBlobShape.path(points) }
        shape.removeAnimation(forKey: VoiceBlobShape.morphKey)
    }

    func cycleEnded(_ gen: Int) {
        guard gen == generation, morph.finishCycle(random: &VoiceBlobShape.random) else { return }
        playCycle(immediate: false)
    }

    private func playCycle(immediate: Bool) {
        generation += 1
        guard let from = morph.from, let to = morph.to, let (begin, duration) = morph.cycle else { return }
        let steps = VoiceBlobShape.morphSegments
        var values: [CGPath] = []
        values.reserveCapacity(steps + 1)
        for i in 0 ... steps {
            values.append(VoiceBlobShape.path(LoomVoiceBlobGeometry.lerp(from, to, CGFloat(i) / CGFloat(steps))))
        }
        let a = CAKeyframeAnimation(keyPath: "path")
        a.values = values
        a.calculationMode = .linear
        a.timingFunction = VoiceBlobShape.easeOut
        a.duration = duration
        if !immediate { a.beginTime = shape.convertTime(begin, from: nil) }
        a.fillMode = .both
        a.isRemovedOnCompletion = true
        if SnapshotReplay.time != nil {
            SnapshotReplay.pending.append((begin + duration, { [weak self, generation] in
                self?.cycleEnded(generation)
            }))
        } else {
            a.delegate = LoomAnimationCompletion { [weak self, generation] finished in
                guard finished else { return }
                let next = { [weak self] () -> Void in self?.cycleEnded(generation) }
                if !LoomFrameCommit.inNextFrame(next) { next() }
            }
        }
        shape.path = values[steps]
        shape.add(a, forKey: VoiceBlobShape.morphKey)
    }
}

final class VoiceBlobLayer: LoomLayer {
    static let segmentError: [(Int, CGFloat)] = [(2, 0.082), (3, 0.026), (4, 0.0104), (6, 0.0027), (8, 0.001)]
    static let bounceSettling: CFTimeInterval = {
        let a = CASpringAnimation()
        a.mass = CGFloat(LoomVoiceBlobSpring.appear.mass)
        a.stiffness = CGFloat(LoomVoiceBlobSpring.appear.stiffness)
        a.damping = CGFloat(LoomVoiceBlobSpring.appear.damping)
        return a.settlingDuration
    }()

    var blobs: [VoiceBlobShape] = []
    var configKey: Value = .null
    var active = false
    var audioLevel: CGFloat = 0
    var level = LoomVoiceBlobLevel()
    var springCenter: CGPoint = .zero
    let waves = CALayer()
    var pending = false

    override func commonInit() {
        super.commonInit()
        masksToBounds = false
        waves.anchorPoint = .zero
        waves.actions = VoiceBlobShape.noActions
        addSublayer(waves)
    }

    func reset() {
        for b in blobs {
            b.stop(SnapshotReplay.time ?? CACurrentMediaTime())
            b.container.removeFromSuperlayer()
        }
        waves.removeAllAnimations()
        blobs = []
        configKey = .null
        active = false
        pending = false
        audioLevel = 0
        level = LoomVoiceBlobLevel()
    }

    func presentationLevel(_ now: CFTimeInterval) -> CGFloat {
        active ? level.current(at: now) : level.value
    }

    override func configure(_ e: Element, theme: LoomTheme) {
        let s = e.style
        if s.blobs != configKey || blobs.isEmpty {
            reset()
            configKey = s.blobs
            blobs = LoomVoiceBlobConfig.backToFront(s.blobs).map(VoiceBlobShape.init)
            waves.addSublayer(blobs[0].container)
            waves.addSublayer(blobs[1].container)
            addSublayer(blobs[2].container)
            layoutContent()
        }
        let color = theme.color(s.foreground ?? s.tint, default: "accent")
        for b in blobs {
            let fill = b.config.isCircle ? color : color.copy(alpha: color.alpha * b.config.opacity)
            if b.shape.fillColor != fill { b.shape.fillColor = fill }
        }
        let now = SnapshotReplay.time ?? CACurrentMediaTime()
        let normalized = LoomVoiceBlobLevel.normalized(s.value, max: s.maxValue)
        if normalized != audioLevel {
            audioLevel = normalized
            for b in blobs { b.morph.hear(audioLevel) }
            if active && !pending { retarget(now) }
        }
        if s.animated != active {
            if s.animated { start(now) } else { stop(now) }
        }
    }

    private func retarget(_ now: CFTimeInterval) {
        let current = presentationLevel(now)
        level = LoomVoiceBlobLevel(current, to: audioLevel, since: now)
        applyLevel(now)
    }

    private func applyLevel(_ now: CFTimeInterval) {
        let delta = level.target - level.value
        let visible = blobs.filter(\.config.isVisible)
        guard let settle = level.settling else {
            for b in visible {
                b.shape.removeAnimation(forKey: VoiceBlobShape.levelKey)
                let sc = b.config.scale(level.target)
                b.shape.transform = CATransform3DMakeScale(sc, sc, 1)
            }
            return
        }
        let amplitude = visible.map { ($0.config.maxScale - $0.config.minScale) * max(bounds.width, bounds.height) }.max() ?? 0
        let reach = abs(delta) * amplitude
        let segments = VoiceBlobLayer.segmentError.first { $0.1 * reach < 0.05 }?.0 ?? 8
        let lambda = 60 * log(1 / Double(LoomVoiceBlobLevel.decay))
        let a = lambda * settle / Double(segments)
        let e = exp(-a)
        let timing = CAMediaTimingFunction(controlPoints: 1.0 / 3, Float(a / (1 - e) / 3), 2.0 / 3, Float(1 - a * e / (1 - e) / 3))
        let timings = [CAMediaTimingFunction](repeating: timing, count: segments)
        var levels: [CGFloat] = []
        levels.reserveCapacity(segments + 1)
        var k: CGFloat = 1
        for _ in 0 ... segments {
            levels.append(level.value * k + level.target * (1 - k))
            k *= CGFloat(e)
        }
        for b in visible {
            let anim = CAKeyframeAnimation(keyPath: "transform.scale")
            anim.values = levels.map { NSNumber(value: Double(b.config.scale($0))) }
            anim.timingFunctions = timings
            anim.calculationMode = .linear
            anim.duration = settle
            anim.fillMode = .both
            anim.isRemovedOnCompletion = true
            let sc = b.config.scale(level.target)
            b.shape.transform = CATransform3DMakeScale(sc, sc, 1)
            b.shape.add(anim, forKey: VoiceBlobShape.levelKey)
        }
    }

    private func freezeLevel(_ now: CFTimeInterval) {
        let current = presentationLevel(now)
        level = LoomVoiceBlobLevel(current, to: current, since: now)
        for b in blobs where b.config.isVisible {
            b.shape.removeAnimation(forKey: VoiceBlobShape.levelKey)
            let sc = b.config.scale(current)
            b.shape.transform = CATransform3DMakeScale(sc, sc, 1)
        }
    }

    private func start(_ now: CFTimeInterval) {
        active = true
        if blobs.prefix(2).contains(where: \.config.isVisible) { spring(waves, .appear) }
        pending = true
        if let time = SnapshotReplay.time {
            SnapshotReplay.pending.append((time, { [weak self] in self?.flushStart() }))
        } else {
            let flush = { [weak self] () -> Void in self?.flushStart() }
            if !LoomFrameCommit.inNextFrame(flush) { DispatchQueue.main.async(execute: flush) }
        }
    }

    private func flushStart() {
        guard pending, active else { return }
        pending = false
        let now = SnapshotReplay.time ?? CACurrentMediaTime()
        for b in blobs { b.start(now) }
        level = LoomVoiceBlobLevel(level.value, to: audioLevel, since: now)
        applyLevel(now)
    }

    private func stop(_ now: CFTimeInterval) {
        if pending {
            pending = false
            level = LoomVoiceBlobLevel(level.value, to: level.value, since: now)
        } else {
            freezeLevel(now)
        }
        active = false
        if blobs.prefix(2).contains(where: \.config.isVisible) { spring(waves, .disappear) }
        for b in blobs { b.stop(now) }
    }

    private func centered(_ s: CGFloat) -> CATransform3D {
        var t = CATransform3DMakeTranslation(springCenter.x, springCenter.y, 0)
        t = CATransform3DScale(t, s, s, 1)
        return CATransform3DTranslate(t, -springCenter.x, -springCenter.y, 0)
    }

    private func spring(_ layer: CALayer, _ spring: LoomVoiceBlobSpring) {
        let a = CASpringAnimation(keyPath: "transform")
        a.mass = CGFloat(spring.mass)
        a.stiffness = CGFloat(spring.stiffness)
        a.damping = CGFloat(spring.damping)
        a.duration = spring.duration ?? VoiceBlobLayer.bounceSettling
        a.initialVelocity = 0
        a.timingFunction = VoiceBlobShape.linear
        a.fromValue = NSValue(caTransform3D: centered(spring.from))
        a.toValue = NSValue(caTransform3D: centered(spring.to))
        a.isRemovedOnCompletion = spring.duration == nil
        a.fillMode = .forwards
        a.speed = Float(a.duration / LoomVoiceBlobSpring.playback)
        layer.add(a, forKey: "transform")
    }

    override func layoutContent() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let scale = max(1, contentsScale)
        springCenter = CGPoint(x: floor(bounds.width / 2 * scale) / scale, y: floor(bounds.height / 2 * scale) / scale)
        let now = SnapshotReplay.time ?? CACurrentMediaTime()
        waves.frame = bounds
        for b in blobs {
            b.container.contentsScale = scale
            b.shape.contentsScale = scale
            let changed = b.morph.size != bounds.size
            b.layout(bounds)
            if changed && active && !pending { b.start(now) }
        }
        CATransaction.commit()
    }
}
