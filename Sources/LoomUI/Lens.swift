import AppKit
import LoomGeometry
import LoomNavigation

final class LoomLensRuntime {
    static let shared = LoomLensRuntime()

    static var portalType: CALayer.Type? {
        guard #available(macOS 26.0, *), LoomGlassTemplates.available else { return nil }
        return validatedPortalType
    }

    private static let validatedPortalType: CALayer.Type? = {
        guard let type = NSClassFromString("CAPortalLayer") as? CALayer.Type,
              supports(type, setters: ["sourceLayer": "@", "hidesSourceLayer": "B", "matchesPosition": "B", "matchesTransform": "B"]) else { return nil }
        return type
    }()

    private let layerTypes: [String: CALayer.Type]
    private let effectTypes: [String: NSObject.Type]
    private let filterClass: NSObjectProtocol
    private let filterSelector = NSSelectorFromString("filterWithName:")

    private init?() {
        guard let portalType = Self.portalType else { return nil }
        var layerTypes: [String: CALayer.Type] = ["CAPortalLayer": portalType]
        var effectTypes: [String: NSObject.Type] = [:]
        for name in ["CABackdropLayer", "CASDFLayer", "CASDFElementLayer"] {
            guard let type = NSClassFromString(name) as? CALayer.Type else { return nil }
            layerTypes[name] = type
        }
        for name in ["CASDFOutputEffect", "CASDFGlassDisplacementEffect", "CASDFKeyFillHighlightEffect"] {
            guard let type = NSClassFromString(name) as? NSObject.Type else { return nil }
            effectTypes[name] = type
        }
        guard let filterType = NSClassFromString("CAFilter"),
              let filterClass = filterType as AnyObject as? NSObjectProtocol,
              let factory = class_getClassMethod(filterType, filterSelector),
              Self.matches(factory, result: "@", arguments: ["@"]),
              Self.supports(filterType, setters: ["name": "@"]),
              Self.supports(layerTypes["CABackdropLayer"]!, setters: ["scale": "d"]),
              Self.supports(layerTypes["CASDFLayer"]!, setters: ["effect": "@", "smoothness": "d"]),
              Self.supports(layerTypes["CASDFElementLayer"]!, setters: ["mode": "@", "operation": "@"]),
              Self.supports(effectTypes["CASDFOutputEffect"]!, setters: ["minimum": "d", "maximum": "d"]),
              Self.supports(effectTypes["CASDFGlassDisplacementEffect"]!, setters: ["height": "d", "curvature": "d", "angle": "d", "maskOffset": "d"]),
              Self.supports(effectTypes["CASDFKeyFillHighlightEffect"]!, setters: [
                "keyColor": "^{CGColor", "fillColor": "^{CGColor", "keyHeight": "d", "fillHeight": "d",
                "keyAngle": "d", "fillAngle": "d", "keySpread": "d", "fillSpread": "d",
                "keyAmount": "d", "fillAmount": "d", "curvature": "d",
              ]) else {
            return nil
        }
        self.layerTypes = layerTypes
        self.effectTypes = effectTypes
        self.filterClass = filterClass
        guard makeFilter("glassBackground", inputs: LoomGlassLensFilterConfiguration.requiredBackgroundInputs) != nil,
              makeFilter("glassForeground", inputs: LoomGlassLensFilterConfiguration.foregroundInputs) != nil,
              makeFilter("gaussianBlur", inputs: ["inputRadius", "inputNormalizeEdges"]) != nil,
              makeFilter("colorMatrix", inputs: ["inputColorMatrix", "inputPremultipliedValues"]) != nil,
              makeFilter("vibrantColorMatrix", inputs: ["inputColorMatrix", "inputClamp"]) != nil,
              makeFilter("displacementMap", inputs: ["inputAmount", "inputSourceSublayerName"]) != nil else {
            return nil
        }
    }

    static func hasSetter(_ object: NSObject, key: String) -> Bool {
        object.responds(to: NSSelectorFromString("set" + key.prefix(1).uppercased() + key.dropFirst() + ":"))
    }

    private static func supports(_ type: AnyClass, setters: [String: String]) -> Bool {
        for (key, argument) in setters {
            let selector = NSSelectorFromString("set" + key.prefix(1).uppercased() + key.dropFirst() + ":")
            guard let method = class_getInstanceMethod(type, selector), matches(method, result: "v", arguments: [argument]) else { return false }
        }
        return true
    }

    private static func matches(_ method: Method, result: String, arguments: [String]) -> Bool {
        guard method_getNumberOfArguments(method) == arguments.count + 2 else { return false }
        let returnType = method_copyReturnType(method)
        defer { free(returnType) }
        guard String(cString: returnType).hasPrefix(result) else { return false }
        for (index, expected) in arguments.enumerated() {
            guard let argument = method_copyArgumentType(method, UInt32(index + 2)) else { return false }
            let actual = String(cString: argument)
            free(argument)
            guard actual.hasPrefix(expected) else { return false }
        }
        return true
    }

    func layer(_ name: String) -> CALayer {
        let layer = layerTypes[name]!.init()
        layer.anchorPoint = .zero
        layer.masksToBounds = false
        return layer
    }

    func effect(_ name: String) -> NSObject {
        effectTypes[name]!.init()
    }

    func makeFilter(_ name: String, inputs: Set<String>) -> NSObject? {
        guard let filter = filterClass.perform(filterSelector, with: name)?.takeUnretainedValue() as? NSObject,
              filter.responds(to: NSSelectorFromString("inputKeys")),
              let keys = filter.value(forKey: "inputKeys") as? [String], inputs.isSubset(of: Set(keys)) else {
            return nil
        }
        return filter
    }

}

typealias LoomLensAnimation = LoomGlassLensAnimation

public enum LoomControlLens {
    public static var enabled: () -> Bool = { !NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency }
}

struct LoomLensSource {
    let layer: CALayer
    let frame: CGRect
    let bounds: CGRect
    let magnificationCenter: CGPoint
}

final class LoomLensPortal {
    let layer: CALayer

    init(source: CALayer, runtime: LoomLensRuntime) {
        layer = runtime.layer("CAPortalLayer")
        layer.anchorPoint = CGPoint(x: 0.5, y: 0.5)
        layer.setValue(source, forKey: "sourceLayer")
        layer.setValue(true, forKey: "hidesSourceLayer")
        layer.setValue(false, forKey: "matchesPosition")
        layer.setValue(false, forKey: "matchesTransform")
    }

    func remove() {
        layer.setValue(nil, forKey: "sourceLayer")
        layer.removeFromSuperlayer()
    }
}

final class LoomLensRestingBackdrop {
    let layer = CALayer()
    private let backdrop: CALayer
    private let tint = CALayer()

    init?(runtime: LoomLensRuntime) {
        guard let blur = runtime.makeFilter("gaussianBlur", inputs: ["inputRadius", "inputNormalizeEdges"]) else { return nil }
        blur.setValue("lensRestingBlur", forKey: "name")
        blur.setValue(true, forKey: "inputNormalizeEdges")
        backdrop = runtime.layer("CABackdropLayer")
        backdrop.filters = [blur]
        layer.name = "lensRestingBackground"
        layer.anchorPoint = .zero
        layer.masksToBounds = true
        tint.anchorPoint = .zero
        layer.addSublayer(backdrop)
        layer.addSublayer(tint)
    }

    func update(frame: CGRect, opacity: CGFloat, blurRadius: CGFloat, tintColor: CGColor?, scale: CGFloat, animation: LoomLensAnimation) {
        let bounds = CGRect(origin: .zero, size: frame.size)
        animation.frame(layer, frame)
        animation.update(layer, key: "cornerRadius", value: frame.height / 2)
        animation.update(layer, key: "opacity", value: Float(opacity))
        for child in [backdrop, tint] {
            animation.frame(child, bounds)
            child.contentsScale = scale
        }
        layer.contentsScale = scale
        backdrop.setValue(scale, forKey: "scale")
        backdrop.setValue(blurRadius, forKeyPath: "filters.lensRestingBlur.inputRadius")
        tint.backgroundColor = tintColor
    }

    func remove() {
        layer.removeAllAnimations()
        layer.removeFromSuperlayer()
    }
}

final class LoomLensSurface {
    static let renderOutset = LoomGlassLensLayerStack.renderOutset

    private let layers: LoomGlassLensLayerStack
    var backdrop: CALayer { layers.backdrop }
    var surface: CALayer { layers.surface }
    var unlensedContent: CALayer { layers.unlensedContent }

    private let runtime: LoomLensRuntime
    private var portals: [ObjectIdentifier: LoomLensPortal] = [:]
    private var unlensedPortals: [ObjectIdentifier: LoomLensPortal] = [:]

    var portalCount: Int { portals.count }

    private static func highlightMatrixValue() -> NSValue {
        let matrix: [Float] = [
            1.1201999, -0.1894, -0.019, 0, 0.1471,
            -0.0563, 0.98709995, -0.0191, 0, 0.1471,
            -0.0563, -0.1893, 1.1574, 0, 0.1471,
            0, 0, 0, 1, 0,
        ]
        return NSValue(bytes: matrix, objCType: "{CAColorMatrix=ffffffffffffffffffff}")
    }

    init?(runtime: LoomLensRuntime) {
        guard let layers = LoomGlassLensLayerStack(
            makeLayer: runtime.layer,
            makeEffect: runtime.effect,
            makeFilter: runtime.makeFilter,
            hasSetter: LoomLensRuntime.hasSetter,
            highlightMatrix: Self.highlightMatrixValue,
            white: CGColor(red: 1, green: 1, blue: 1, alpha: 1),
            clear: CGColor(red: 0, green: 0, blue: 0, alpha: 0),
            black: CGColor(red: 0, green: 0, blue: 0, alpha: 1)
        ) else { return nil }
        self.layers = layers
        self.runtime = runtime
    }

    func update(frame: CGRect, progress: CGFloat, canvasSize: CGSize, sources: [LoomLensSource], scale: CGFloat, animation: LoomLensAnimation) {
        layers.update(frame: frame, progress: progress, canvasSize: canvasSize, scale: scale, animation: animation)
        updatePortals(sources: sources, frame: frame, progress: progress, scale: scale, animation: animation)
    }

    private func updatePortals(sources: [LoomLensSource], frame: CGRect, progress: CGFloat, scale: CGFloat, animation: LoomLensAnimation) {
        let identifiers = Set(sources.map { ObjectIdentifier($0.layer) })
        for identifier in Array(portals.keys) where !identifiers.contains(identifier) {
            portals.removeValue(forKey: identifier)?.remove()
            unlensedPortals.removeValue(forKey: identifier)?.remove()
        }
        for (index, source) in sources.enumerated() {
            let identifier = ObjectIdentifier(source.layer)
            let portal: LoomLensPortal
            if let existing = portals[identifier] {
                portal = existing
            } else {
                portal = LoomLensPortal(source: source.layer, runtime: runtime)
                portals[identifier] = portal
                unlensedPortals[identifier] = LoomLensPortal(source: source.layer, runtime: runtime)
            }
            if layers.content.sublayers?.indices.contains(index + 1) != true || layers.content.sublayers?[index + 1] !== portal.layer {
                layers.content.insertSublayer(portal.layer, at: UInt32(index + 1))
            }
            portal.layer.contentsScale = scale
            if let original = unlensedPortals[identifier] {
                if unlensedContent.sublayers?.indices.contains(index) != true || unlensedContent.sublayers?[index] !== original.layer {
                    unlensedContent.insertSublayer(original.layer, at: UInt32(index))
                }
                original.layer.frame = source.frame
                original.layer.bounds = source.bounds
                original.layer.contentsScale = scale
            }
            let magnification = 1 + 0.1 * progress
            let position = CGPoint(x: source.magnificationCenter.x + (source.frame.midX - source.magnificationCenter.x) * magnification - frame.minX, y: source.magnificationCenter.y + (source.frame.midY - source.magnificationCenter.y) * magnification - frame.minY)
            animation.update(portal.layer, key: "bounds", value: NSValue(rect: source.bounds))
            animation.update(portal.layer, key: "position", value: NSValue(point: position))
            animation.update(portal.layer, key: "transform", value: NSValue(caTransform3D: CATransform3DMakeScale(magnification, magnification, 1)))
        }
    }

    func remove() {
        for portal in Array(portals.values) + Array(unlensedPortals.values) { portal.remove() }
        portals.removeAll()
        unlensedPortals.removeAll()
        backdrop.removeFromSuperlayer()
        unlensedContent.removeFromSuperlayer()
        surface.removeFromSuperlayer()
    }
}

final class LoomLensLayers {
    private struct State: Equatable {
        let frame: CGRect
        let progress: CGFloat
        let size: CGSize
        let scale: CGFloat
        let restingTint: CGColor?
        let sources: [CGRect]
    }

    let root = LoomLensLayers.plain()
    let content = LoomLensLayers.plain()
    private let backdropHost = LoomLensLayers.plain()
    private let contentClip = LoomLensLayers.plain()
    private let unlensed = LoomLensLayers.plain()
    private let surfaceHost = LoomLensLayers.plain()
    private let contentMask = CAShapeLayer()
    private let runtime: LoomLensRuntime?
    private var state: State?
    private(set) var metal: LoomMetalLens?
    private(set) var surface: LoomLensSurface?
    private var restingBackdrop: LoomLensRestingBackdrop?
    private var cleanup: DispatchWorkItem?
    private var generation = 0

    static func plain() -> CALayer {
        let l = CALayer()
        l.anchorPoint = .zero
        l.masksToBounds = false
        l.delegate = LoomActionlessDelegate.shared
        return l
    }

    static var available: Bool { LoomMetalGlass.usable || LoomLensRuntime.shared != nil }

    static func make() -> LoomLensLayers? {
        if LoomMetalGlass.usable { return LoomLensLayers(runtime: nil) }
        return LoomLensRuntime.shared.map { LoomLensLayers(runtime: $0) }
    }

    init(runtime: LoomLensRuntime?) {
        self.runtime = runtime
        for l in [backdropHost, contentClip, unlensed, surfaceHost] { root.addSublayer(l) }
        contentClip.addSublayer(content)
        contentMask.anchorPoint = .zero
        contentMask.fillRule = .evenOdd
        contentMask.fillColor = CGColor(red: 0, green: 0, blue: 0, alpha: 1)
    }

    deinit {
        cleanup?.cancel()
        surface?.remove()
        metal?.remove()
    }

    var hasSurface: Bool { surface != nil || (metal != nil && (state?.progress ?? 0) > 0) }
    var currentFrame: CGRect? { state?.frame }
    var currentProgress: CGFloat? { state?.progress }

    func layoutHost(_ bounds: CGRect) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        root.frame = bounds
        content.frame = bounds
        contentClip.frame = bounds
        CATransaction.commit()
    }

    func update(lensFrame: CGRect, progress rawProgress: CGFloat, backingScale: CGFloat, animation: LoomLensAnimation, restingBlurRadius: CGFloat, restingTint: CGColor?, sources: [LoomLensSource]) {
        guard lensFrame.width.isFinite, lensFrame.height.isFinite, lensFrame.minX.isFinite, lensFrame.minY.isFinite, rawProgress.isFinite, backingScale.isFinite else {
            reset()
            return
        }
        let bounds = root.bounds
        let next = State(frame: lensFrame, progress: min(1, max(0, rawProgress)), size: bounds.size, scale: max(1, backingScale), restingTint: restingTint, sources: sources.map { $0.frame })
        guard next != state else { return }
        let previous = state
        state = next
        generation += 1
        cleanup?.cancel()
        cleanup = nil
        guard let runtime else {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            for l in [contentClip, unlensed, content] { l.frame = bounds }
            let lens = metal ?? LoomMetalLens(in: surfaceHost)
            if metal == nil {
                metal = lens
                surfaceHost.frame = bounds
                lens.update(frame: previous?.frame ?? next.frame, progress: previous?.progress ?? 0, scale: next.scale, restingTint: restingTint, animation: .immediate)
            }
            lens.update(frame: next.frame, progress: next.progress, scale: next.scale, restingTint: restingTint, animation: animation)
            CATransaction.commit()
            return
        }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        for l in [contentClip, unlensed] { l.frame = bounds }
        let renderBounds = bounds.union(next.frame).insetBy(dx: -LoomLensSurface.renderOutset, dy: -LoomLensSurface.renderOutset)
        for l in [backdropHost, surfaceHost] {
            l.frame = renderBounds
            l.bounds = renderBounds
        }
        content.frame = bounds
        contentMask.frame = bounds
        contentMask.contentsScale = next.scale
        if restingBlurRadius > 0, next.frame.width > 0, next.frame.height > 0 {
            if restingBackdrop == nil, let backdrop = LoomLensRestingBackdrop(runtime: runtime) {
                restingBackdrop = backdrop
                backdropHost.insertSublayer(backdrop.layer, at: 0)
                let initial = previous ?? next
                backdrop.update(frame: initial.frame, opacity: 1 - initial.progress, blurRadius: restingBlurRadius, tintColor: restingTint, scale: next.scale, animation: .immediate)
            }
            restingBackdrop?.update(frame: next.frame, opacity: 1 - next.progress, blurRadius: restingBlurRadius, tintColor: restingTint, scale: next.scale, animation: animation)
        } else {
            restingBackdrop?.remove()
            restingBackdrop = nil
        }
        if next.progress > 0, surface == nil, next.frame.width > 0, next.frame.height > 0, let surface = LoomLensSurface(runtime: runtime) {
            self.surface = surface
            backdropHost.addSublayer(surface.backdrop)
            unlensed.addSublayer(surface.unlensedContent)
            surfaceHost.addSublayer(surface.surface)
            let initialFrame = previous?.frame ?? next.frame
            surface.update(frame: initialFrame, progress: 0, canvasSize: next.size, sources: sources, scale: next.scale, animation: .immediate)
            contentMask.path = maskPath(frame: initialFrame)
            surface.unlensedContent.mask = contentMask
        }
        if let surface {
            surface.update(frame: next.frame, progress: next.progress, canvasSize: next.size, sources: sources, scale: next.scale, animation: animation)
            animation.update(contentMask, key: "path", value: maskPath(frame: next.frame))
        }
        CATransaction.commit()
        if next.progress == 0 {
            if animation.duration > 0, surface != nil {
                let generation = self.generation
                let cleanup = DispatchWorkItem { [weak self] in
                    guard let self, self.generation == generation, self.state?.progress == 0 else { return }
                    self.removeSurface()
                }
                self.cleanup = cleanup
                DispatchQueue.main.asyncAfter(deadline: .now() + animation.duration, execute: cleanup)
            } else {
                removeSurface()
            }
        }
    }

    private func maskPath(frame: CGRect) -> CGPath {
        let path = CGMutablePath()
        path.addRect(root.bounds.union(frame).insetBy(dx: -128, dy: -128))
        path.addRoundedRect(in: frame, cornerWidth: frame.height / 2, cornerHeight: frame.height / 2)
        return path
    }

    func reset() {
        cleanup?.cancel()
        cleanup = nil
        generation += 1
        state = nil
        removeSurface()
        restingBackdrop?.remove()
        restingBackdrop = nil
        metal?.remove()
        metal = nil
    }

    private func removeSurface() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        contentMask.removeAllAnimations()
        surface?.remove()
        surface = nil
        cleanup = nil
        CATransaction.commit()
    }
}
