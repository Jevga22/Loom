import AppKit
import LoomCore

enum LoomBlur {
    static let keyPath = LoomBlurFilter.keyPath
    static let animationKey = "loom.blur"
    static let keyframeKey = "loom.kf.blur"

    static func filter(_ radius: CGFloat) -> NSObject { LoomBlurFilter.make(radius) }

    static func radius(_ layer: CALayer) -> CGFloat {
        guard layer.filters?.isEmpty == false, let n = layer.value(forKeyPath: keyPath) as? NSNumber else { return 0 }
        return CGFloat(n.doubleValue)
    }

    static func shownRadius(_ layer: CALayer) -> CGFloat {
        guard layer.animation(forKey: animationKey) != nil || layer.animation(forKey: keyframeKey) != nil, let p = layer.presentation() else { return radius(layer) }
        return radius(p)
    }

    static func install(_ l: LoomLayer, radius: CGFloat) {
        l.filters = (l.surface?.morphology?.filters ?? []) + [filter(radius)]
        l.hasFilters = true
    }

    static func setModel(_ l: LoomLayer, _ radius: CGFloat) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if l.hasFilters {
            l.setValue(NSNumber(value: Double(radius)), forKeyPath: keyPath)
        } else {
            install(l, radius: radius)
        }
        CATransaction.commit()
    }

    static func remove(_ l: LoomLayer) {
        l.removeAnimation(forKey: animationKey)
        guard l.hasFilters else { return }
        l.filters = l.surface?.morphology?.filters
        l.hasFilters = false
    }

    static func animate(_ l: LoomLayer, _ a: CAAnimation, key: String) {
        a.delegate = LoomAnimationCompletion { [weak l] finished in
            guard finished, let l, l.superlayer != nil, l.hasFilters,
                  l.animation(forKey: animationKey) == nil, l.animation(forKey: keyframeKey) == nil else { return }
            if radius(l) == 0 { remove(l) }
        }
        l.add(a, forKey: key)
    }

    static func basic(from: CGFloat, to: CGFloat, duration: Double, timing: CAMediaTimingFunction) -> CABasicAnimation {
        let a = CABasicAnimation(keyPath: keyPath)
        a.fromValue = NSNumber(value: Double(from))
        a.toValue = NSNumber(value: Double(to))
        a.duration = duration
        a.timingFunction = timing
        return a
    }
}

extension Renderer {
    func applyBlur(_ l: LoomLayer, _ s: ElementStyle) {
        let target = min(limits.blur, max(0, s.blur))
        guard target > 0 || l.hasFilters else { return }
        let curve = l.animating && l.curve != nil && !l.geometryOnly && !CATransaction.disableActions() ? l.curve : nil
        let current = LoomBlur.radius(l)
        if l.hasFilters, current == target {
            return
        }
        guard let curve else {
            if target == 0, l.animation(forKey: LoomBlur.keyframeKey) == nil {
                LoomBlur.remove(l)
            } else {
                l.removeAnimation(forKey: LoomBlur.animationKey)
                LoomBlur.setModel(l, target)
            }
            return
        }
        let from = l.hasFilters ? LoomBlur.shownRadius(l) : 0
        LoomBlur.setModel(l, target)
        LoomBlur.animate(l, curve.animation(keyPath: LoomBlur.keyPath, from: NSNumber(value: Double(from)), to: NSNumber(value: Double(target))), key: LoomBlur.animationKey)
    }

    func appearBlur(_ l: LoomLayer, side: LoomTransition.Side, duration: Double, timing: CAMediaTimingFunction) {
        guard let radius = side.blurRadius, radius > 0 else { return }
        let model = l.hasFilters ? LoomBlur.radius(l) : 0
        if !l.hasFilters { LoomBlur.install(l, radius: 0) }
        let a = side.blurDuration != nil ? LoomBlur.basic(from: min(limits.blur, radius), to: model, duration: side.blurDuration!, timing: CAMediaTimingFunction(name: .easeOut)) : LoomBlur.basic(from: min(limits.blur, radius), to: model, duration: duration, timing: timing)
        LoomBlur.animate(l, a, key: LoomBlur.animationKey)
    }

    func exitBlur(_ l: LoomLayer, side: LoomTransition.Side, duration: Double, timing: CAMediaTimingFunction) {
        guard let radius = side.blurRadius, radius > 0 else { return }
        let from = l.hasFilters ? LoomBlur.shownRadius(l) : 0
        if !l.hasFilters { LoomBlur.install(l, radius: 0) }
        let a = side.blurDuration != nil ? LoomBlur.basic(from: from, to: min(limits.blur, radius), duration: side.blurDuration!, timing: CAMediaTimingFunction(name: .easeOut)) : LoomBlur.basic(from: from, to: min(limits.blur, radius), duration: duration, timing: timing)
        a.fillMode = .forwards
        a.isRemovedOnCompletion = false
        l.add(a, forKey: LoomBlur.animationKey)
    }
}
