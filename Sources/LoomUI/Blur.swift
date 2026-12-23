import LoomCore

extension LoomBlur {
    static func install(_ l: LoomLayer, radius: CGFloat) {
        l.filters = (l.surface?.morphology?.filters ?? []) + [filter(radius)]
        l.hasFilters = true
    }

    static func setModel(_ l: LoomLayer, _ radius: CGFloat) {
        LoomLayerTransaction.begin(animated: false)
        if l.hasFilters {
            l.setValue(NSNumber(value: Double(radius)), forKeyPath: keyPath)
        } else {
            install(l, radius: radius)
        }
        LoomLayerTransaction.commit()
    }

    static func remove(_ l: LoomLayer) {
        l.removeAnimation(forKey: animationKey)
        guard l.hasFilters else { return }
        l.filters = l.surface?.morphology?.filters
        l.hasFilters = false
    }
}

extension Renderer {
    func applyBlur(_ l: LoomLayer, _ s: ElementStyle) {
        let target = LoomBlurUpdatePlan.clampedRadius(requested: s.blur, limit: limits.blur)
        guard LoomBlurUpdatePlan.shouldUpdate(target: target, hasFilters: l.hasFilters) else { return }
        let curve = l.animating && l.curve != nil && !l.geometryOnly && !LoomLayerTransaction.actionsDisabled ? l.curve : nil
        let current = LoomBlur.radius(l)
        if LoomBlurUpdatePlan.isUnchanged(hasFilters: l.hasFilters, current: current, target: target) {
            return
        }
        guard let curve else {
            if LoomBlurUpdatePlan.shouldRemoveBlur(target: target, hasKeyframeAnimation: l.animation(forKey: LoomBlur.keyframeKey) != nil) {
                LoomBlur.remove(l)
            } else {
                l.removeAnimation(forKey: LoomBlur.animationKey)
                LoomBlur.setModel(l, target)
            }
            return
        }
        let from = LoomBlurUpdatePlan.animationStart(hasFilters: l.hasFilters, shownRadius: LoomBlur.shownRadius(l))
        LoomBlur.setModel(l, target)
        LoomBlur.animate(l, curve.animation(keyPath: LoomBlur.keyPath, from: NSNumber(value: Double(from)), to: NSNumber(value: Double(target))), key: LoomBlur.animationKey)
    }
}
