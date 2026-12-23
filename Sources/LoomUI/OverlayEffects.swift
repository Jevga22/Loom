import AppKit
import LoomCore

public protocol LoomOverlayEffect: AnyObject {
    var layer: CALayer { get }
    func play(finished: @escaping () -> Void)
}

public typealias LoomOverlayEffectFactory = (_ name: String, _ size: CGSize) -> LoomOverlayEffect?

final class LoomOverlayLayer: CALayer {
    override func action(forKey event: String) -> CAAction? { NSNull() }
}

final class LoomOverlayEffects {
    let container = LoomOverlayLayer()
    private var running: [ObjectIdentifier: (effect: LoomOverlayEffect?, layer: CALayer, finish: () -> Void)] = [:]

    init() {
        container.anchorPoint = .zero
        container.zPosition = 10_000
        container.masksToBounds = false
    }

    var isEmpty: Bool { running.isEmpty }
    var count: Int { running.count }

    func add(_ effect: LoomOverlayEffect?, layer: CALayer, finish: @escaping () -> Void) -> ObjectIdentifier {
        let key = ObjectIdentifier(layer)
        running[key] = (effect, layer, finish)
        container.addSublayer(layer)
        return key
    }

    func remove(_ key: ObjectIdentifier) {
        guard let entry = running.removeValue(forKey: key) else { return }
        entry.layer.removeAllAnimations()
        entry.layer.removeFromSuperlayer()
        entry.finish()
    }

    func removeAll() {
        for key in Array(running.keys) { remove(key) }
    }
}

extension LoomParabola {
    @discardableResult
    public static func animate(_ layer: CALayer, fromPoint: NSPoint, toPoint: NSPoint, in window: NSWindow, completion: ((Bool) -> Void)? = nil, duration: Double = 0.2) -> LoomPresentationHost {
        let overlay = LoomPresentationHost(frame: CGRect(origin: .zero, size: window.frame.size))
        window.contentView?.addSubview(overlay)
        let from = overlay.convert(fromPoint, from: nil)
        let to = overlay.convert(toPoint, from: nil)
        layer.removeFromSuperlayer()
        layer.frame.origin = CGPoint(x: to.x - layer.frame.width / 2, y: to.y - layer.frame.height / 2)
        overlay.layer?.addSublayer(layer)
        animate(layer, from: from, to: to, duration: duration) { [weak overlay] completed in
            CATransaction.begin()
            completion?(completed)
            CATransaction.commit()
            DispatchQueue.main.async { overlay?.removeFromSuperview() }
        }
        return overlay
    }

    public static func animate(_ flying: CALayer, from: CGPoint, to: CGPoint, duration: Double, elevation: CGFloat = 50,
                               peak: Double = 2, begin: CFTimeInterval = 0, removeOnCompletion: Bool = true, completion: ((Bool) -> Void)? = nil) {
        let path = points(from: from, to: to, elevation: elevation)
        let move = CAKeyframeAnimation(keyPath: "position")
        move.values = path.map { NSValue(point: $0) }
        move.duration = duration
        move.calculationMode = .linear
        move.timingFunction = CAMediaTimingFunction(name: .linear)
        move.beginTime = begin
        move.fillMode = .both
        move.isRemovedOnCompletion = removeOnCompletion
        move.delegate = completion.map(LoomAnimationCompletion.init)
        flying.add(move, forKey: "position")
        if peak != 1 {
            let grow = CABasicAnimation(keyPath: "transform.scale")
            grow.fromValue = 1
            grow.toValue = peak
            grow.duration = duration / 2
            grow.autoreverses = true
            grow.timingFunction = CAMediaTimingFunction(name: .linear)
            grow.beginTime = begin
            grow.fillMode = .both
            grow.isRemovedOnCompletion = removeOnCompletion
            flying.add(grow, forKey: "transform.scale")
        }
    }
}

extension LoomView {
    static let installEffectsLibrary: Void = {
        LoomStandardLibrary.pluginActions["effects.play"] = { args, call in
            guard let view = call.origin as? LoomView, args.count >= 2, let name = args[0].asString, let at = args[1].asString else { return }
            view.playOverlayEffect(name, at: at, options: args.count > 2 ? args[2] : .null, call: call)
        }
        LoomStandardLibrary.pluginActions["effects.fly"] = { args, call in
            guard let view = call.origin as? LoomView, args.count >= 3, let to = args[2].asString else { return }
            view.flyOverlayEffect(args[0].asString ?? "", from: args[1], to: to, options: args.count > 3 ? args[3] : .null, call: call)
        }
    }()

    static var overlayReduceMotion: Bool {
        LoomStandardLibrary.reduceMotionOverride ?? NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    }

    private var overlayLayer: LoomOverlayEffects? {
        if let overlayState { return overlayState }
        guard let host = layer else { return nil }
        let made = LoomOverlayEffects()
        made.container.frame = host.bounds
        host.addSublayer(made.container)
        overlayState = made
        return made
    }

    var overlayLimit: Int { trust == .app ? 64 : 8 }

    var overlayEffectCount: Int { overlayState?.count ?? 0 }

    private static func handler(_ options: LoomOverlayOptions, call: LoomCall) -> () -> Void {
        guard let then = options.then else { return {} }
        let send = call.send
        return { send(then, []) }
    }

    private func overlayRect(_ value: Value) -> CGRect? {
        if let id = value.asString {
            guard let e = element(id: id), !e.style.hidden else { return nil }
            return rect(of: e)
        }
        return LoomOverlayOptions.rect(value)
    }

    private func finishOverlay(after duration: Double, _ work: @escaping () -> Void) {
        #if DEBUG || LOOM_TEST_CLOCK
        if frameClock?.manual == true {
            var elapsed = 0.0
            var cancel: (() -> Void)?
            var done = false
            cancel = loomFrames(maxFps: 0) { dt in
                guard !done else { return }
                elapsed += dt
                if elapsed >= duration - 1e-6 {
                    done = true
                    cancel?()
                    work()
                }
            }
            return
        }
        #endif
        DispatchQueue.main.asyncAfter(deadline: .now() + duration, execute: work)
    }

    private func overlayBeginTime(_ layer: CALayer) -> CFTimeInterval {
        layer.convertTime(CACurrentMediaTime(), from: nil)
    }

    func playOverlayEffect(_ name: String, at id: String, options: Value, call: LoomCall) {
        let options = LoomOverlayOptions(options)
        let then = LoomView.handler(options, call: call)
        updateNow()
        guard let target = element(id: id), !target.style.hidden, let overlay = overlayLayer, overlay.count < overlayLimit else { then(); return }
        let rect = rect(of: target)
        let size = options.size(fallback: rect.size)
        let center = options.center(in: rect, rightToLeft: userInterfaceLayoutDirection == .rightToLeft)
        guard size.width > 0, size.height > 0, let effect = overlayEffects?(name, size) else { then(); return }
        overlay.container.frame = layer?.bounds ?? overlay.container.frame
        let shown = effect.layer
        shown.frame = CGRect(x: center.x - size.width / 2, y: center.y - size.height / 2, width: size.width, height: size.height)
        let key = overlay.add(effect, layer: shown, finish: then)
        effect.play { [weak overlay] in DispatchQueue.main.async { overlay?.remove(key) } }
        finishOverlay(after: options.duration(fallback: 3)) { [weak overlay] in overlay?.remove(key) }
    }

    func flyOverlayEffect(_ name: String, from: Value, to id: String, options: Value, call: LoomCall) {
        let options = LoomOverlayOptions(options)
        let then = LoomView.handler(options, call: call)
        updateNow()
        guard !LoomView.overlayReduceMotion, let start = overlayRect(from), let target = element(id: id), !target.style.hidden,
              let overlay = overlayLayer, overlay.count < overlayLimit else { then(); return }
        let end = rect(of: target)
        let size = options.size(fallback: end.size)
        let duration = options.duration(fallback: 0.2)
        guard duration > 0, size.width > 0, size.height > 0, let effect = overlayEffects?(name, size) else { then(); return }
        overlay.container.frame = layer?.bounds ?? overlay.container.frame
        let a = CGPoint(x: start.midX, y: start.midY), b = CGPoint(x: end.midX, y: end.midY)
        let flying = effect.layer
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        flying.frame = CGRect(x: b.x - size.width / 2, y: b.y - size.height / 2, width: size.width, height: size.height)
        let key = overlay.add(effect, layer: flying, finish: then)
        let begin = overlayBeginTime(overlay.container)
        LoomParabola.animate(flying, from: a, to: b, duration: duration, elevation: options.elevation, peak: options.scale, begin: begin, removeOnCompletion: false)
        CATransaction.commit()
        effect.play {}
        finishOverlay(after: duration) { [weak overlay] in overlay?.remove(key) }
    }
}
