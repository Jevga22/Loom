import AppKit
import LoomCore
import LoomCoreAnimationCA
import LoomGeometry

public enum LoomGlassPressMotion: Equatable {
    case immediate
    case liftOn
    case liftOff

    var spring: LoomSpring? {
        switch self {
        case .immediate: return nil
        case .liftOn: return .liftOn
        case .liftOff: return .liftOff
        }
    }
}

final class LoomHostedSubviewPress {
    static let animationKey = "loom.hostedSubviewPress"

    private var model = LoomHostedSubviewPressModel()

    var isTracking: Bool { model.isTracking }

    func begin(at point: CGPoint, in view: LoomView) {
        for change in model.begin(at: point, in: view.hostedSubviewPressRegions) { animate(change, in: view) }
    }

    func move(to point: CGPoint, in view: LoomView) {
        if let change = model.move(to: point) { animate(change, in: view) }
    }

    func end(in view: LoomView) {
        if let change = model.end() { animate(change, in: view) }
    }

    private func animate(_ change: LoomHostedSubviewPressModel.Change, in view: LoomView) {
        let region = change.region, pressed = change.pressed
        let center = view.convertToLayer(CGPoint(x: region.rect.midX, y: region.rect.midY))
        for subview in view.subviews where region.rect.contains(subview.frame) {
            guard let layer = subview.layer else { continue }
            let target = CATransform3D(region.transform(center: center, anchor: layer.position))
            let spring = LoomView.pressSpring(keyPath: "transform", on: pressed)
            spring.fromValue = NSValue(caTransform3D: pressed ? CATransform3DIdentity : target)
            spring.toValue = NSValue(caTransform3D: pressed ? target : CATransform3DIdentity)
            layer.add(spring, forKey: Self.animationKey)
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

    func glassElement(id: String) -> Element? {
        var first: Element?
        var glass: Element?
        func visit(_ e: Element) {
            if glass != nil { return }
            if e.style.id == id {
                if first == nil { first = e }
                if (e.renderObject as? LoomLayer)?.surface?.hostedGlass != nil || LoomGlassTouch.isInteractive(e) {
                    glass = e
                    return
                }
            }
            e.children.forEach(visit)
        }
        visit(runtime.root)
        return glass ?? first
    }

    @discardableResult
    public func pressGlass(id: String, transform: CATransform3D?, motion: LoomGlassPressMotion) -> Bool {
        guard let e = glassElement(id: id), let l = e.renderObject as? LoomLayer else { return false }
        if transform == nil, l.pressTransform == nil { return true }
        LoomGlassTouch.apply(l, transform, spring: motion.spring)
        return true
    }

    @discardableResult
    public func pressScale(_ e: Element, on: Bool) -> Bool {
        guard e.style.pressScale != 1, let l = e.renderObject as? CALayer else { return false }
        if on && !Self.allowsPressScaling { return true }
        if LoomView.pressScale(l, e.style.pressScale, on) { followPress(of: e, layer: l) }
        return true
    }

    public func hostedGlassFrame(id: String) -> CGRect? {
        guard let root = layer, let e = element(id: id), let l = e.renderObject as? LoomLayer else { return nil }
        let target: CALayer
        if let slot = l.surface?.hostedGlass, slot.group != nil, let placed = slot.placedLayers.first {
            target = placed
        } else {
            target = l
        }
        guard let parent = target.superlayer else { return nil }
        let frame: CGRect
        if target.animationKeys()?.isEmpty == false, let presentation = target.presentation() {
            frame = presentation.frame
        } else {
            frame = target.frame
        }
        return parent.convert(frame, to: root)
    }

    public func isGlassGrouped(id: String) -> Bool {
        guard let e = element(id: id), let l = e.renderObject as? LoomLayer else { return false }
        return l.surface?.hostedGlass?.group != nil
    }

    public func hostedGlassGroup(id: String) -> LoomHostedGlassGroup? {
        guard let e = element(id: id), let l = e.renderObject as? LoomLayer else { return nil }
        return l.surface?.hostedGlass?.group?.group
    }

    public func hostedGlassView(id: String) -> NSView? {
        guard let e = element(id: id), let l = e.renderObject as? LoomLayer else { return nil }
        return l.surface?.hostedGlass?.glass.view
    }

    public func removeLayerAnimations(id: String) {
        guard let e = element(id: id), let l = e.renderObject as? CALayer else { return }
        l.removeAllAnimations()
    }
}
