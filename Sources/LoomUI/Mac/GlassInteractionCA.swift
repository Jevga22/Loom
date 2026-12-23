import AppKit
import LoomCore

struct LoomGlassPlacementMotion {
    let interval: LoomGlassPlacementInterval
    var start: CFTimeInterval { interval.start }
    let timing: CAMediaTimingFunction

    static func recordInstallation(of animation: CAAnimation, at time: CFTimeInterval) {
        animation.setValue(time, forKey: LoomGlassPlacementScanPolicy.installationKey)
    }

    static func isGeometryPath(_ path: String) -> Bool {
        LoomGlassPlacementCurve.isGeometryPath(path)
    }

    static func geometry(_ animation: CAAnimation) -> CABasicAnimation? {
        let child: CAAnimation
        if let group = animation as? CAAnimationGroup {
            guard let animations = group.animations, animations.count == 1 else { return nil }
            child = animations[0]
        } else {
            child = animation
        }
        guard let basic = child as? CABasicAnimation, let path = basic.keyPath, isGeometryPath(path) else { return nil }
        return basic
    }

    static func hasUnitLayerSpeed(from layer: CALayer) -> Bool {
        GlassInteractionPlan.hasUnitLayerSpeed(from: layer, speed: { $0.speed }, superlayer: { $0.superlayer })
    }

    static func installationTime(of animation: CAAnimation) -> CFTimeInterval? {
        animation.value(forKey: LoomGlassPlacementScanPolicy.installationKey) as? Double
    }

    func matches(_ animation: CAAnimation) -> Bool {
        guard let geometry = Self.geometry(animation), LoomGlassPlacementScanPolicy.matchesAnimation(
            isAdditive: geometry.isAdditive, outerSpeed: animation.speed, geometrySpeed: geometry.speed
        ) else { return false }
        return interval.matches(installed: Self.installationTime(of: animation), beginTime: animation.beginTime)
    }

    init?(_ outer: CAAnimation, geometry: CABasicAnimation, on layer: CALayer, now: CFTimeInterval, justInstalled: Bool) {
        guard LoomGlassPlacementScanPolicy.isEligibleBasicAnimation(
            isAdditive: geometry.isAdditive, outerSpeed: outer.speed, geometrySpeed: geometry.speed,
            outerAutoreverses: outer.autoreverses, geometryAutoreverses: geometry.autoreverses,
            outerRepeatCount: outer.repeatCount, geometryRepeatCount: geometry.repeatCount,
            outerRepeatDuration: outer.repeatDuration, geometryRepeatDuration: geometry.repeatDuration
        ) else { return nil }
        let spring = geometry as? CASpringAnimation
        guard let interval = LoomGlassPlacementInterval(
            now: now, localNow: layer.convertTime(now, from: nil), installed: Self.installationTime(of: outer),
            justInstalled: justInstalled, beginTime: outer.beginTime, offset: outer.timeOffset,
            child: outer is CAAnimationGroup ? (geometry.beginTime, geometry.timeOffset) : nil,
            duration: geometry.duration, spring: spring.map { (Double($0.mass), Double($0.stiffness)) },
            localTime: { layer.convertTime($0, from: nil) }
        ) else { return nil }
        self.interval = interval
        if spring != nil {
            let c = LoomGlassPlacementScanPolicy.springTimingControlPoints
            timing = CAMediaTimingFunction(controlPoints: c.0, c.1, c.2, c.3)
        } else {
            timing = geometry.timingFunction ?? CAMediaTimingFunction(name: .linear)
        }
    }

    func transition(at now: CFTimeInterval) -> LoomGlassTransition? {
        guard let remaining = interval.remaining(at: now) else { return nil }
        return LoomGlassTransition(duration: remaining.duration, timingFunction: remainingTiming(at: remaining.progress))
    }

    private func remainingTiming(at time: Double) -> CAMediaTimingFunction {
        guard time > 0 else { return timing }
        var a: [Float] = [0, 0], b: [Float] = [0, 0]
        timing.getControlPoint(at: 1, values: &a)
        timing.getControlPoint(at: 2, values: &b)
        let p1 = CGPoint(x: CGFloat(a[0]), y: CGFloat(a[1]))
        let p2 = CGPoint(x: CGFloat(b[0]), y: CGFloat(b[1]))
        guard let next = LoomGlassPlacementCurve.remainingControlPoints(p1: p1, p2: p2, at: time) else { return timing }
        return CAMediaTimingFunction(controlPoints: Float(next.c1.x), Float(next.c1.y), Float(next.c2.x), Float(next.c2.y))
    }
}

struct LoomGlassPlacementGeometry {
    var frameValue: LoomGlassPlacementFrame
    var position: CGPoint { frameValue.position }
    var bounds: CGRect { frameValue.bounds }
    var origin: CGPoint { frameValue.origin }

    init(_ layer: CALayer) {
        frameValue = LoomGlassPlacementFrame(position: layer.position, bounds: layer.bounds, anchor: layer.anchorPoint)
    }

    static func frame(_ layer: CALayer) -> CGRect {
        guard !CATransform3DIsIdentity(layer.transform) else { return layer.frame }
        return Self(layer).frameValue.unrotatedFrame
    }

    mutating func sample(_ geometry: CABasicAnimation, on layer: CALayer, startsLater: Bool) {
        let from = startsLater ? geometry.fromValue as? NSValue : nil
        let presentation = layer.presentation()
        let scalar = (from as? NSNumber).map { CGFloat($0.doubleValue) }
        frameValue.sample(path: geometry.keyPath, point: from?.pointValue, rect: from?.rectValue,
                          size: from?.sizeValue, scalar: scalar, presentedPosition: presentation?.position,
                          presentedBounds: presentation?.bounds)
    }
}

extension CALayer: LoomGlassMemberLayer {
    var unpressedShift: CGPoint? {
        guard let pressed = self as? LoomLayer, pressed.pressTransform != nil else { return nil }
        let geometry = LoomGlassPlacementGeometry(pressed)
        let style = pressed.owner.flatMap { Renderer.localTransform($0, $0.style, pose: true) } ?? CATransform3DIdentity
        return CGPoint(x: geometry.origin.x - geometry.bounds.minX + style.m41, y: geometry.origin.y - geometry.bounds.minY + style.m42)
    }
}

extension Renderer {
    func blendingGlassMotion(from member: CALayer, to group: CALayer, joining: Bool, now: CFTimeInterval)
        -> (motion: LoomGlassPlacementMotion, initialFrame: CGRect, layer: CALayer, key: String)? {
        guard LoomGlassPlacementMotion.hasUnitLayerSpeed(from: member) else { return nil }
        var initialFrame = joining ? Self.unpressedGlassFrame(member, in: group) : .zero
        var best: (motion: LoomGlassPlacementMotion, layer: CALayer, key: String)?
        var current: CALayer? = member
        while let layer = current, layer !== group {
            var sampled: LoomGlassPlacementGeometry?
            for key in layer.animationKeys() ?? [] {
                guard let outer = layer.animation(forKey: key), let geometry = LoomGlassPlacementMotion.geometry(outer) else { continue }
                let installed = LoomGlassPlacementMotion.installationTime(of: outer)
                let fresh: Bool
                switch LoomGlassPlacementScanPolicy.scanCandidate(
                    isAdditive: geometry.isAdditive, installed: installed, mayMove: (layer as? LoomLayer)?.mayMove == true,
                    passStart: glassMotionPassStart, joining: joining, outerSpeed: outer.speed, geometrySpeed: geometry.speed
                ) {
                case .abort: return nil
                case .skip: continue
                case let .evaluate(justInstalled): fresh = justInstalled
                }
                guard let motion = LoomGlassPlacementMotion(outer, geometry: geometry, on: layer, now: now, justInstalled: fresh) else { continue }
                if GlassInteractionPlan.picksLongestEnding(currentEnd: best.map { $0.motion.interval.start + $0.motion.interval.duration }, candidateStart: motion.interval.start, candidateDuration: motion.interval.duration) {
                    best = (motion, layer, key)
                }
                if joining {
                    var start = sampled ?? LoomGlassPlacementGeometry(layer)
                    start.sample(geometry, on: layer, startsLater: LoomGlassPlacementScanPolicy.shouldSampleFromRest(
                        justInstalled: fresh, now: now, motionStart: motion.start
                    ))
                    sampled = start
                }
            }
            if let sampled {
                initialFrame = LoomGlassPlacementFrame.adjustedInitialFrame(
                    initialFrame,
                    sampled: sampled.frameValue,
                    model: LoomGlassPlacementGeometry(layer).frameValue,
                    isMember: layer === member
                )
            }
            current = layer.superlayer
        }
        guard current === group, let best else { return nil }
        return (best.motion, joining ? snap(initialFrame) : .zero, best.layer, best.key)
    }
}

final class LoomPressedGlass {
    weak var element: Element?
    weak var layer: CALayer?
    var press: CATransform3D
    let views = NSHashTable<NSView>.weakObjects()

    init(element: Element, layer: CALayer, press: CATransform3D) {
        self.element = element
        self.layer = layer
        self.press = press
    }
}

extension LoomView {
    func followGlassPress(_ glass: Element, press: CATransform3D?, spring: LoomSpring?) {
        let id = ObjectIdentifier(glass)
        let entry: LoomPressedGlass?
        let inside: [NSView]
        if let press, let layer = glass.renderObject as? CALayer {
            let pressed: LoomPressedGlass
            if let existing = pressedGlass[id], existing.element === glass {
                pressed = existing
            } else {
                pressed = LoomPressedGlass(element: glass, layer: layer, press: press)
                for e in renderer.controls.values where LoomView.isInside(e, glass) {
                    if let view = nativeView(for: e) { pressed.views.add(view) }
                }
            }
            pressed.layer = layer
            pressed.press = press
            pressedGlass[id] = pressed
            entry = pressed
            inside = pressed.views.allObjects
        } else {
            guard let removed = pressedGlass.removeValue(forKey: id) else { return }
            entry = nil
            inside = removed.views.allObjects
        }
        for view in inside { followPress(view, entry, spring: spring) }
    }

    func dropReleasedGlass() {
        for (key, entry) in pressedGlass where entry.element == nil || entry.layer == nil {
            pressedGlass[key] = nil
            for view in entry.views.allObjects { followPress(view, nil, spring: nil) }
        }
    }

    static func isInside(_ e: Element, _ ancestor: Element) -> Bool {
        LoomGlassPressGeometry.isInside(e, ancestor)
    }

    func pressedGlass(over e: Element) -> LoomPressedGlass? {
        GlassInteractionPlan.pressedAncestor(over: e, parent: { $0.parent }) { x in
            guard let entry = pressedGlass[ObjectIdentifier(x)], entry.element === x, entry.layer != nil else { return nil }
            return entry
        }
    }

    func unpressedFrame(_ r: CGRect, by glass: LoomPressedGlass, in content: CALayer?) -> CGRect {
        let p = glass.press
        guard let l = glass.layer, let parent = l.superlayer, p.m11 != 0, p.m22 != 0 else { return r }
        let space = content ?? renderer.root
        let (c, t) = LoomView.pressGeometry(l, parent, p, in: space)
        return LoomGlassPressGeometry.unpressedFrame(r, center: c, translation: t, scaleX: p.m11, scaleY: p.m22)
    }

    static func pressGeometry(_ l: CALayer, _ parent: CALayer, _ p: CATransform3D, in space: CALayer) -> (center: CGPoint, translation: CGPoint) {
        let c = space.convert(l.position, from: parent)
        let o = space.convert(CGPoint.zero, from: parent)
        let m = space.convert(CGPoint(x: p.m41, y: p.m42), from: parent)
        return (c, GlassInteractionPlan.pressOffset(origin: o, moved: m))
    }

    func followPress(_ view: NSView, _ glass: LoomPressedGlass?, spring: LoomSpring?) {
        guard let layer = view.layer else { return }
        var target = CATransform3DIdentity
        if let glass, let l = glass.layer, let parent = l.superlayer, let space = layer.superlayer ?? view.superview?.layer {
            let p = glass.press
            let (c, t) = LoomView.pressGeometry(l, parent, p, in: space)
            let translation = LoomGlassPressGeometry.translation(position: layer.position, center: c, offset: t, scaleX: p.m11, scaleY: p.m22)
            target.m11 = p.m11
            target.m22 = p.m22
            target.m41 = translation.x
            target.m42 = translation.y
        }
        if LoomGlassTouchPolicy.shouldSkipFollowPress(hasSpring: spring != nil, transformsEqual: CATransform3DEqualToTransform(layer.transform, target)) { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let from = layer.presentation()?.transform ?? layer.transform
        if spring != nil { layer.removeAnimation(forKey: LoomGlassTouch.key) }
        layer.transform = target
        if LoomGlassTouchPolicy.shouldAnimatePress(hasSpring: spring != nil, transformsEqual: CATransform3DEqualToTransform(from, target)), let spring {
            let curve = LoomCurve(kind: .spring(mass: Double(spring.mass), stiffness: Double(spring.stiffness), damping: Double(spring.damping)), duration: 0, delay: 0)
            let a = curve.animation(keyPath: "transform", from: NSValue(caTransform3D: from), to: NSValue(caTransform3D: target))
            a.fillMode = .both
            layer.add(a, forKey: LoomGlassTouch.key)
        }
        CATransaction.commit()
    }
}

extension LoomSpring {
    private init(_ parameters: LoomGlassPressSpringParameters) {
        self.init(mass: parameters.mass, stiffness: parameters.stiffness, damping: parameters.damping)
    }

    static let liftOn = LoomSpring(LoomGlassPressSpringParameters.liftOn)
    static let liftOff = LoomSpring(LoomGlassPressSpringParameters.liftOff)

    static let pressScale: LoomSpring = {
        let spring = CASpringAnimation(keyPath: "transform")
        spring.mass = 5
        spring.stiffness = 900
        spring.damping = 88
        let scaled = GlassInteractionPlan.scaledPressSpring(mass: 5, stiffness: 900, damping: 88, settlingDuration: spring.settlingDuration)
        return LoomSpring(mass: scaled.mass, stiffness: scaled.stiffness, damping: scaled.damping)
    }()
}

final class LoomGlassTouch {
    weak var element: Element?
    weak var view: LoomView?
    let start: CGPoint
    let external: ((Element, CATransform3D?, LoomGlassPressMotion) -> Bool)?
    static let key = LoomGlassTouchPolicy.animationKey

    init(element: Element, start: CGPoint, external: ((Element, CATransform3D?, LoomGlassPressMotion) -> Bool)? = nil) {
        self.element = element
        self.start = start
        self.external = external
    }

    static func isInteractive(_ e: Element) -> Bool {
        LoomGlassTouchPlan.isInteractive(e)
    }

    static func target(_ e: Element) -> Element? {
        LoomGlassTouchPlan.target(e)
    }

    static func ancestorPressed(_ e: Element) -> Element? {
        LoomGlassTouchPlan.ancestorPressed(e)
    }

    static func transform(size: CGSize, tracking: Bool, stretch: CGPoint) -> CATransform3D {
        let s = LoomGlassTouchPlan.stretch(size: size, tracking: tracking, delta: stretch)
        return transform(s)
    }

    private static func transform(_ s: LoomGlassStretch) -> CATransform3D {
        var m = CATransform3DIdentity
        m.m11 = CGFloat(s.scaleX)
        m.m22 = CGFloat(s.scaleY)
        m.m41 = CGFloat(s.tx)
        m.m42 = CGFloat(s.ty)
        return m
    }

    static func apply(_ l: LoomLayer, _ press: CATransform3D?, spring: LoomSpring?) {
        l.pressTransform = press
        let style = l.owner.flatMap { Renderer.localTransform($0, $0.style, pose: true) } ?? CATransform3DIdentity
        let target = press.map { CATransform3DConcat(style, $0) } ?? style
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let from = l.presentation()?.transform ?? l.transform
        l.removeAnimation(forKey: key)
        l.transform = target
        if LoomGlassTouchPolicy.shouldAnimatePress(hasSpring: spring != nil, transformsEqual: CATransform3DEqualToTransform(from, target)), let spring {
            let curve = LoomCurve(kind: .spring(mass: Double(spring.mass), stiffness: Double(spring.stiffness), damping: Double(spring.damping)), duration: 0, delay: 0)
            let a = curve.animation(keyPath: "transform", from: NSValue(caTransform3D: from), to: NSValue(caTransform3D: target))
            a.fillMode = .both
            l.add(a, forKey: key)
        }
        CATransaction.commit()
        if let tier = l.surface?.hostedGlass?.group {
            Renderer.pressGlassMembers(of: l, in: tier, transform: press ?? CATransform3DIdentity, spring: spring)
        }
    }

    @discardableResult
    func update(_ p: CGPoint, tracking: Bool, animated: Bool) -> Bool {
        guard let e = element else { return false }
        let layer = e.renderObject as? LoomLayer
        let action = LoomGlassTouchPolicy.decide(
            start: start, point: p, tracking: tracking, animated: animated, hasExternal: external != nil,
            hasLayer: layer != nil, metalUsable: LoomMetalGlass.usable, hasMetalGlass: view != nil && layer?.surface?.metalGlass != nil,
            isInteractive: Self.isInteractive(e), elementSize: e.frame.size, layerSize: layer?.bounds.size ?? .zero
        )
        switch action {
        case let .external(stretch, motion):
            return external!(e, stretch.map(Self.transform), motion)
        case let .missingLayer(release):
            if release { view?.followGlassPress(e, press: nil, spring: nil) }
        case .metal:
            if let view, let layer {
                view.renderer.metalPress(layer, local: layer.convert(p, from: view.content), tracking: tracking)
            }
        case let .apply(stretch, motion):
            let press = stretch.map(Self.transform)
            if let layer { Self.apply(layer, press, spring: motion.spring) }
            view?.followGlassPress(e, press: press, spring: motion.spring)
        }
        return true
    }
}

extension LoomView {
    @discardableResult
    public func pressGlass(id: String, transform: CATransform3D, spring: LoomSpring?) -> Bool {
        guard let element = glassElement(id: id), let layer = element.renderObject as? LoomLayer, let glass = layer.surface?.hostedGlass else { return false }
        if let tier = glass.group {
            Renderer.pressGlassMembers(of: layer, in: tier, transform: transform, spring: spring)
        } else {
            LoomGlassTouch.apply(layer, CATransform3DIsIdentity(transform) ? nil : transform, spring: spring)
        }
        followGlassPress(element, press: CATransform3DIsIdentity(transform) ? nil : transform, spring: spring)
        return true
    }
}

extension LoomHostedSubviewPressModel.Change {
    func animate(in view: LoomView, key: String) {
        let center = view.convertToLayer(CGPoint(x: region.rect.midX, y: region.rect.midY))
        for subview in view.subviews where region.rect.contains(subview.frame) {
            guard let layer = subview.layer else { continue }
            let target = CATransform3D(region.transform(center: center, anchor: layer.position))
            let spring = LoomView.pressSpring(keyPath: "transform", on: pressed)
            spring.fromValue = NSValue(caTransform3D: pressed ? CATransform3DIdentity : target)
            spring.toValue = NSValue(caTransform3D: pressed ? target : CATransform3DIdentity)
            layer.add(spring, forKey: key)
        }
    }
}

extension LoomView {
    static func pressSpring(keyPath: String, on: Bool) -> CASpringAnimation {
        let spring = CASpringAnimation(keyPath: keyPath)
        spring.mass = 5
        spring.stiffness = 900
        spring.damping = 88
        spring.duration = spring.settlingDuration
        spring.timingFunction = CAMediaTimingFunction(name: .linear)
        spring.speed = Float(spring.duration / 0.3)
        spring.isRemovedOnCompletion = !on
        spring.fillMode = .forwards
        return spring
    }

    public static func glassPressTransform(size: CGSize, stretch: CGPoint) -> CATransform3D {
        LoomGlassTouch.transform(size: size, tracking: true, stretch: stretch)
    }

    @discardableResult
    public func pressGlass(id: String, transform: CATransform3D?, motion: LoomGlassPressMotion) -> Bool {
        guard let e = glassElement(id: id), let l = e.renderObject as? LoomLayer else { return false }
        if transform == nil, l.pressTransform == nil { return true }
        LoomGlassTouch.apply(l, transform, spring: motion.spring)
        return true
    }

    public func hostedGlassView(id: String) -> NSView? {
        guard let e = element(id: id), let l = e.renderObject as? LoomLayer else { return nil }
        return l.surface?.hostedGlass?.glass.view
    }
}
