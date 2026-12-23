import Foundation
import LoomCoreAnimation
import QuartzCore

public enum LoomBlur {
    public static let keyPath = LoomBlurFilter.keyPath
    public static let animationKey = "loom.blur"
    public static let keyframeKey = "loom.kf.blur"

    public static func filter(_ radius: CGFloat) -> NSObject { LoomBlurFilter.make(radius) }

    public static func radius(_ layer: CALayer) -> CGFloat {
        guard layer.filters?.isEmpty == false, let n = layer.value(forKeyPath: keyPath) as? NSNumber else { return 0 }
        return CGFloat(n.doubleValue)
    }

    public static func shownRadius(_ layer: CALayer) -> CGFloat {
        guard layer.animation(forKey: animationKey) != nil || layer.animation(forKey: keyframeKey) != nil, let p = layer.presentation() else { return radius(layer) }
        return radius(p)
    }

    public static func basic(from: CGFloat, to: CGFloat, duration: Double, timing: CAMediaTimingFunction) -> CABasicAnimation {
        let a = CABasicAnimation(keyPath: keyPath)
        a.fromValue = NSNumber(value: Double(from))
        a.toValue = NSNumber(value: Double(to))
        a.duration = duration
        a.timingFunction = timing
        return a
    }
}

public final class LoomVariableBlur {
    public static let layerName = "loom.variableBlur"
    public static let maskSourceName = "mask_source"
    public static let backdropClass: CALayer.Type? = NSClassFromString("CABackdropLayer") as? CALayer.Type

    public static func filter(_ name: String) -> NSObject? {
        guard let cls = NSClassFromString("CAFilter"), let object = cls as AnyObject as? NSObjectProtocol else { return nil }
        for selector in [Selector(("filterWithType:")), NSSelectorFromString("filterWithName:")] where object.responds(to: selector) {
            if let result = object.perform(selector, with: name)?.takeUnretainedValue() as? NSObject {
                return result
            }
        }
        return nil
    }

    public let layer: CALayer
    public let radius: CGFloat
    public let maskSource: CALayer?
    private var maskKey: (any Equatable)?
    private var mask: CGImage?

    public init?(radius: CGFloat, delegate: CALayerDelegate) {
        guard let cls = LoomVariableBlur.backdropClass else { return nil }
        layer = cls.init()
        layer.name = LoomVariableBlur.layerName
        layer.anchorPoint = .zero
        layer.delegate = delegate
        self.radius = radius
        if #available(macOS 26.0, *) {
            let source = CALayer()
            source.name = LoomVariableBlur.maskSourceName
            source.anchorPoint = .zero
            source.delegate = delegate
            layer.addSublayer(source)
            maskSource = source
        } else {
            maskSource = nil
        }
        applyFilter()
    }

    private func applyFilter() {
        guard let blur = LoomVariableBlur.filter("variableBlur") else { return }
        blur.setValue(radius, forKey: "inputRadius")
        blur.setValue(true, forKey: "inputNormalizeEdges")
        if maskSource != nil {
            blur.setValue(LoomVariableBlur.maskSourceName, forKey: "inputSourceSublayerName")
        } else {
            guard let mask else { return }
            blur.setValue(mask, forKey: "inputMaskImage")
        }
        LoomLayerTransaction.still {
            layer.filters = [blur]
        }
    }

    public func updateMask<Key: Equatable>(_ key: Key, makeImage: () -> CGImage?) {
        guard key != (maskKey as? Key) else { return }
        maskKey = key
        mask = makeImage()
        if let maskSource {
            maskSource.contents = mask
        } else {
            applyFilter()
        }
    }
}

extension CALayer {
    public func updateInspectionOutline(_ makeFrames: () -> [(CGRect, CGColor, CGColor?)]) {
        let host: CALayer
        if let existing = sublayers?.first(where: { $0.name == "loom.inspect" }) {
            host = existing
        } else {
            host = CALayer()
            host.name = "loom.inspect"
            host.zPosition = 2000
            addSublayer(host)
        }
        LoomLayerTransaction.begin(animated: false)
        host.frame = bounds
        let frames = makeFrames()
        var layers = host.sublayers ?? []
        while layers.count < frames.count {
            let l = CALayer()
            l.borderWidth = 1
            host.addSublayer(l)
            layers.append(l)
        }
        for (i, l) in layers.enumerated() {
            if i < frames.count {
                l.isHidden = false
                l.frame = frames[i].0.integral
                l.borderColor = frames[i].1
                l.backgroundColor = frames[i].2
            } else {
                l.isHidden = true
            }
        }
        LoomLayerTransaction.commit()
    }
}

private final class Stroke: CAShapeLayer {
    override func action(forKey event: String) -> CAAction? { NSNull() }
}

extension CALayer {
    public func removeStalledAnimations() {
        for key in animationKeys() ?? [] {
            guard let animation = self.animation(forKey: key),
                  LoomInactivePausePolicy.isStalledAnimation(
                    repeatsForever: Self.loomRepeatsForever(animation),
                    isRemovedOnCompletion: animation.isRemovedOnCompletion,
                    key: key
                  ) else { continue }
            removeAnimation(forKey: key)
        }
        for sub in sublayers ?? [] { sub.removeStalledAnimations() }
        mask?.removeStalledAnimations()
    }

    public func pauseRepeatingAnimations(visit: (CALayer) -> Bool,
                                         alreadyPaused: (CALayer) -> Bool,
                                         didPause: (CALayer) -> Void) {
        guard visit(self) else { return }
        let keys = animationKeys() ?? []
        switch LoomInactivePausePolicy.visit(hasAnimations: !keys.isEmpty, speed: speed,
                                             alreadyPaused: alreadyPaused(self),
                                             repeatsForever: loomRepeatsForever(keys: keys)) {
        case .skip:
            return
        case .pause:
            pauseAnimations()
            didPause(self)
            return
        case .descend:
            break
        }
        if let sublayers {
            for sub in sublayers {
                sub.pauseRepeatingAnimations(visit: visit, alreadyPaused: alreadyPaused, didPause: didPause)
            }
        }
        mask?.pauseRepeatingAnimations(visit: visit, alreadyPaused: alreadyPaused, didPause: didPause)
    }

    public func loomRepeatsForever() -> Bool {
        guard let keys = animationKeys(), !keys.isEmpty else { return false }
        return loomRepeatsForever(keys: keys)
    }

    private func loomRepeatsForever(keys: [String]) -> Bool {
        keys.contains { key in animation(forKey: key).map { Self.loomRepeatsForever($0) } ?? false }
    }

    private static func loomRepeatsForever(_ animation: CAAnimation) -> Bool {
        LoomInactivePausePolicy.repeatsForever(repeatCount: animation.repeatCount, repeatDuration: animation.repeatDuration)
    }
}

private final class Replicas: CAReplicatorLayer {
    override func action(forKey event: String) -> CAAction? { NSNull() }
}

public final class LoomSampledTextLayers {
    public let head: CALayer
    public let copies: [CALayer]

    public init(source: CALayer, count: Int) {
        func layer() -> CALayer {
            let c = CALayer()
            c.anchorPoint = .zero
            c.frame = source.bounds
            c.contentsGravity = .center
            c.contentsScale = source.contentsScale
            c.opacity = 0
            return c
        }
        head = layer()
        copies = (1 ..< count).map { _ in layer() }
    }

    public func install(on source: CALayer) {
        LoomLayerTransaction.begin(animated: false)
        source.addSublayer(head)
        copies.forEach { source.addSublayer($0) }
        source.opacity = 1
        LoomLayerTransaction.commit()
    }

    public func remove() {
        head.removeFromSuperlayer()
        copies.forEach { $0.removeFromSuperlayer() }
    }

    public func display(_ frame: Any, copy: Any) {
        head.contents = frame is NSNull ? nil : frame
        for layer in copies { layer.contents = copy is NSNull ? nil : copy }
    }
}

public final class LoomCAGradient: CAGradientLayer {
    private var model: LoomStrokeLayer?
    private lazy var stroke = Stroke()

    public override func action(forKey event: String) -> CAAction? { NSNull() }

    public func apply(_ paint: LoomLinearGradient<[CGColor]>) {
        startPoint = paint.start.cgPoint
        endPoint = paint.end.cgPoint
        colors = paint.colors
    }

    public func apply(_ next: LoomStrokeLayer, in transaction: LoomAnimationTransaction, transition: Double? = nil) {
        let previous = model
        guard previous != next else { return }
        model = next
        if previous == nil {
            stroke.fillColor = nil
            stroke.strokeColor = CGColor(gray: 1, alpha: 1)
            stroke.lineCap = .round
            stroke.lineJoin = .round
        }
        if previous == nil || previous?.replicas != next.replicas {
            if previous != nil {
                stroke.removeAllAnimations()
                stroke.removeFromSuperlayer()
                mask = nil
            }
            if let copies = next.replicas {
                let group = Replicas()
                group.instanceCount = copies.count
                group.instanceDelay = copies.delay
                group.instanceTransform = CATransform3DMakeRotation(copies.step, 0, 0, 1)
                group.transform = CATransform3DMakeRotation(copies.rotation, 0, 0, 1)
                group.addSublayer(stroke)
                mask = group
            } else {
                mask = stroke
            }
        }
        if previous?.bounds != next.bounds { frame = next.bounds.cgRect }
        if previous?.bounds != next.bounds || previous?.replicas != next.replicas {
            stroke.frame = next.bounds.cgRect
            if let group = mask as? Replicas {
                group.bounds = next.bounds.cgRect
                group.position = CGPoint(x: next.bounds.midX, y: next.bounds.midY)
            }
        }
        if previous?.stroke.rect != next.stroke.rect {
            stroke.path = CGPath(ellipseIn: next.stroke.rect.cgRect, transform: nil)
        }
        if previous?.stroke.width != next.stroke.width { stroke.lineWidth = next.stroke.width }
        if previous?.end != next.end {
            if let previous, previous.replicas == next.replicas {
                if let transition, transition > 0 {
                    let from = Double(stroke.presentation()?.strokeEnd ?? CGFloat(previous.end))
                    let track = LoomScalarTrack(.strokeEnd, .tween(from, next.end), duration: transition, curve: .easeInOut)
                    transaction.animate(track, on: stroke, key: "strokeEnd")
                } else {
                    stroke.removeAnimation(forKey: "strokeEnd")
                }
            }
            stroke.strokeEnd = next.end
        }
    }

    public func animateMask(_ rotation: LoomScalarTrack, trim: LoomScalarTrack?, in transaction: LoomAnimationTransaction) {
        guard let mask else { return }
        if mask.animation(forKey: "rotation") == nil {
            transaction.animate(rotation, on: mask, key: "rotation")
        }
        if let trim, stroke.animation(forKey: "dash") == nil {
            transaction.animate(trim, on: stroke, key: "dash")
        }
    }
}

extension LoomAnimationTransaction {
    public func commit(_ changes: () -> Void) {
        CATransaction.begin()
        changes()
        CATransaction.commit()
    }

    public func animate(_ track: LoomScalarTrack, on layer: CALayer, key: String, completion: (() -> Void)? = nil) {
        guard track.isValid else {
            completion?()
            return
        }
        let path: String
        switch track.property {
        case .rotation: path = "transform.rotation.z"
        case .opacity: path = "opacity"
        case .strokeStart: path = "strokeStart"
        case .strokeEnd: path = "strokeEnd"
        }
        let animation: CAPropertyAnimation
        switch track.values {
        case let .tween(from, to):
            let basic = CABasicAnimation(keyPath: path)
            basic.fromValue = from
            basic.toValue = to
            animation = basic
        case let .keyframes(keys):
            let frames = CAKeyframeAnimation(keyPath: path)
            frames.keyTimes = keys.map { NSNumber(value: $0.at) }
            frames.values = keys.map { $0.value }
            animation = frames
        }
        let timing: CAMediaTimingFunctionName
        switch track.curve {
        case .linear: timing = .linear
        case .easeOut: timing = .easeOut
        case .easeInOut: timing = .easeInEaseOut
        }
        animation.timingFunction = CAMediaTimingFunction(name: timing)
        animation.duration = track.duration
        if track.repeats { animation.repeatCount = .infinity }
        if let targetTime {
            animation.beginTime = layer.convertTime(targetTime, from: nil)
            animation.fillMode = .backwards
        }
        if let completion {
            commit {
                CATransaction.setCompletionBlock(completion)
                layer.add(animation, forKey: key)
            }
        } else {
            layer.add(animation, forKey: key)
        }
    }
}
