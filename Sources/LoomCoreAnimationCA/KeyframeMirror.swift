import AppKit
import LoomCore

public extension CALayer {
    var loomPosition: CGPoint { CGPoint(x: position.x + transform.m41, y: position.y + transform.m42) }

    func stopLoomMotion() {
        for key in animationKeys() ?? [] where key.hasPrefix(LoomKeyframeMirroring.keyPrefix) { removeAnimation(forKey: key) }
    }
}

public enum LoomKeyframeMirroring {
    public static let keyPrefix = LoomKeyframeMirrorSampling.keyPrefix
    public static let maskName = LoomKeyframeMirrorSampling.maskName
    public static let transformTracks = LoomKeyframeMirrorSampling.transformTracks
    public static let keys = LoomKeyframeMirrorSampling.keys

    public static func remove(from layer: CALayer) {
        for key in keys { layer.removeAnimation(forKey: key) }
        if layer.mask?.name == maskName { layer.mask = nil }
    }

    public static func hasBlurFilter(_ layer: CALayer) -> Bool {
        layer.filters?.contains { ($0 as? NSObject)?.value(forKey: "name") as? String == "gaussianBlur" } == true
    }

    public static func apply(_ k: LoomKeyframes, to layer: CALayer, flippedParent flippedSuperview: Bool, flipped: Bool, _ options: LoomKeyframeMirrorOptions, completion: (() -> Void)?) {
        remove(from: layer)
        let duration = LoomKeyframeMirrorSampling.clampedDuration(k.duration, maximum: options.maximumDuration)
        let timing = LoomKeyframeTiming(k)
        var end = completion.map { done in
            LoomAnimationCompletion { finished in
                if finished || options.completesWhenCut { done() }
            }
        }
        func make(_ path: String, _ values: [Any], additive: Bool, track: String?, times: [Double]?) -> CAAnimation {
            let a = CAKeyframeAnimation(keyPath: path)
            a.values = values
            if let times, times.count == values.count { a.keyTimes = times.map { NSNumber(value: $0) } }
            a.timingFunctions = timing.functions(for: track, values: values.count)
            a.isAdditive = additive
            a.duration = duration
            a.repeatCount = LoomKeyframeMirrorSampling.clampedRepeats(k.repeatCount, maximum: options.maximumRepeats)
            a.autoreverses = k.autoreverse
            if a.repeatCount == .infinity { a.isRemovedOnCompletion = false }
            if options.holdsLastFrame {
                a.isRemovedOnCompletion = false
                a.fillMode = .forwards
            }
            if k.delay > 0 || k.since != nil {
                let start = k.since.map { layer.convertTime($0, from: nil) } ?? layer.convertTime(CACurrentMediaTime(), from: nil)
                a.beginTime = start + LoomKeyframeMirrorSampling.clampedDelay(k.delay, maximum: options.maximumDuration)
                a.fillMode = options.holdsLastFrame ? .both : .backwards
            }
            if let delegate = end {
                a.delegate = delegate
                end = nil
            }
            return a
        }
        if let plan = LoomKeyframeMirrorSampling.transformPlan(for: k, flippedSuperview: flippedSuperview) {
            let size = layer.bounds.size
            let center = CGPoint(x: size.width * (0.5 - layer.anchorPoint.x), y: size.height * (0.5 - layer.anchorPoint.y))
            let transforms: [NSValue] = plan.samples.map { sample in
                let sx = CGFloat(sample.scaleX)
                let sy = CGFloat(sample.scaleY)
                let angle = CGFloat(sample.angleRadians)
                var t = CATransform3DMakeTranslation(center.x + CGFloat(sample.x), center.y + CGFloat(sample.y), 0)
                if angle != 0 { t = CATransform3DRotate(t, angle, 0, 0, 1) }
                t = CATransform3DScale(t, sx, sy, 1)
                t = CATransform3DTranslate(t, -center.x, -center.y, 0)
                return NSValue(caTransform3D: CATransform3DConcat(t, layer.transform))
            }
            layer.add(make("transform", transforms, additive: false, track: plan.track, times: plan.times), forKey: keyPrefix + "transform")
        }
        if let opacities = k.values["opacity"] {
            let values = LoomKeyframeMirrorSampling.clampedOpacities(opacities, modelOpacity: Double(layer.opacity))
            layer.add(make("opacity", values.map { NSNumber(value: $0) }, additive: false, track: "opacity", times: k.times), forKey: keyPrefix + "opacity")
        }
        if let radii = k.values["cornerRadius"] {
            let values = LoomKeyframeMirrorSampling.clampedCornerRadii(radii)
            layer.add(make("cornerRadius", values.map { NSNumber(value: $0) }, additive: false, track: "cornerRadius", times: k.times), forKey: keyPrefix + "cornerRadius")
        }
        if let radii = k.values["blur"], options.maximumBlur > 0 {
            if !hasBlurFilter(layer) { layer.filters = (layer.filters ?? []) + [LoomBlurFilter.make(0)] }
            let values = LoomKeyframeMirrorSampling.clampedBlurRadii(radii, maximumBlur: options.maximumBlur)
            layer.add(make(LoomBlurFilter.keyPath, values.map { NSNumber(value: $0) }, additive: false, track: "blur", times: k.times), forKey: keyPrefix + "blur")
        }
        if k.values.keys.contains(where: LoomKeyframes.maskTracks.contains) {
            let down = layer.superlayer.map { layer.convert(CGPoint(x: 0, y: 1), to: $0).y - layer.convert(CGPoint.zero, to: $0).y } ?? (flipped == flippedSuperview ? 1 : -1)
            let maskYSign = LoomKeyframeMirrorSampling.maskYSign(flippedSuperview: flippedSuperview, down: Double(down))
            LoomKeyframeMaskPlan(k, bounds: layer.bounds, ySign: maskYSign).apply(to: layer, name: maskName) { path, values, additive, track in
                make(path, values, additive: additive, track: track, times: k.times)
            }
            if let mask = layer.mask, mask.name == maskName {
                for track in LoomKeyframes.maskTracks {
                    if let animation = mask.animation(forKey: "loom.kf." + track) {
                        mask.removeAnimation(forKey: "loom.kf." + track)
                        mask.add(animation, forKey: keyPrefix + track)
                    }
                }
            }
        }
        if let end {
            DispatchQueue.main.async { end.animationDidStop(CAAnimation(), finished: true) }
        }
    }
}

public extension LoomKeyframeMaskPlan {
    func apply(to layer: CALayer, name: String = name, make: (String, [Any], Bool, String) -> CAAnimation) {
        guard layer.mask == nil || layer.mask?.name == name else { return }
        let mask = layer.mask ?? CALayer()
        let black = CGColor(gray: 0, alpha: 1)
        mask.name = name
        mask.actions = ["position": NSNull(), "bounds": NSNull(), "backgroundColor": NSNull(), "cornerRadius": NSNull(), "onOrderIn": NSNull(), "onOrderOut": NSNull()]
        if #available(macOS 10.15, *) { mask.cornerCurve = corner == .continuous ? .continuous : corner == .circular ? .circular : layer.cornerCurve }
        mask.backgroundColor = inverted ? nil : black
        mask.borderColor = inverted ? black : nil
        mask.borderWidth = CGFloat(ring)
        mask.bounds = bounds
        mask.position = position
        mask.cornerRadius = CGFloat(radius)
        if layer.mask !== mask { layer.mask = mask }
        for track in tracks {
            mask.add(make(track.path, track.values.map { NSNumber(value: $0) }, track.additive, track.name), forKey: "loom.kf." + track.name)
        }
    }
}

extension CALayer: LoomKeyframeTarget {
    public func applyKeyframes(_ k: LoomKeyframes, _ options: LoomKeyframeMirrorOptions, completion: (() -> Void)?) {
        LoomKeyframeMirroring.apply(k, to: self, flippedParent: options.flipped, flipped: options.flipped, options, completion: completion)
    }

    public func removeKeyframes() { LoomKeyframeMirroring.remove(from: self) }
}

extension NSView: LoomKeyframeTarget {
    public func applyKeyframes(_ k: LoomKeyframes, _ options: LoomKeyframeMirrorOptions, completion: (() -> Void)?) {
        if layer == nil { wantsLayer = true }
        guard let layer else { return }
        LoomKeyframeMirroring.apply(k, to: layer, flippedParent: superview?.isFlipped ?? false, flipped: isFlipped, options, completion: completion)
    }

    public func removeKeyframes() {
        if let layer { LoomKeyframeMirroring.remove(from: layer) }
    }
}
