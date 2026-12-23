import LoomCore

public struct LoomPluginNeeds: OptionSet {
    public let rawValue: UInt8
    public init(rawValue: UInt8) { self.rawValue = rawValue }
    public static let transforms = LoomPluginNeeds(rawValue: 1)
    public static let hitMapping = LoomPluginNeeds(rawValue: 2)
}

extension LoomViewPlugin {
    public func mouseDown(_ view: LoomView, at point: CGPoint, event: LoomInputEvent) -> Bool { false }
    public func mouseDragged(_ view: LoomView, at point: CGPoint) -> Bool { false }
    public func mouseUp(_ view: LoomView, at point: CGPoint) -> Bool { false }
    public func scrollWheel(_ view: LoomView, at point: CGPoint, event: LoomInputEvent) -> Bool { false }
    public func mouseMoved(_ view: LoomView, at point: CGPoint?) {}
    public func keyDown(_ view: LoomView, event: LoomInputEvent) -> Bool { false }
    public func keyUp(_ view: LoomView, event: LoomInputEvent) -> Bool { false }
    public func didScroll(_ view: LoomView, _ scroll: Element) {}
    public func windowChanged(_ view: LoomView) {}
    public func contentTransform(for element: Element) -> CGAffineTransform? { nil }
    public var needs: LoomPluginNeeds { [] }
    public var transformOrder: Int { 100 }
    public var ownsPose: Bool { false }
    public var renderOrder: Int { 100 }
    public var blocksScrollFastPath: Bool { true }
}

public enum LoomPlugins {
    public typealias Factory = (LoomView, Document) -> LoomViewPlugin?

    public private(set) static var factories: [Factory] = []

    public static func register(_ factory: @escaping Factory) {
        factories.append(factory)
    }

    public static func keyName(_ event: LoomInputEvent) -> String {
        switch event.keyCode {
        case 123: return "left"
        case 124: return "right"
        case 125: return "down"
        case 126: return "up"
        case 49: return "space"
        case 36, 76: return "return"
        case 53: return "escape"
        case 48: return "tab"
        case 51: return "delete"
        default: return (event.charactersIgnoringModifiers ?? "").lowercased()
        }
    }
}

extension LoomView {
    public func plugin<T: LoomViewPlugin>(_ type: T.Type) -> T? {
        for p in plugins { if let t = p as? T { return t } }
        return nil
    }

    public func element(withId id: String) -> Element? {
        var found: Element?
        runtime.root.forEachDescendant { e in
            if found == nil, e.style.id == id { found = e }
        }
        return found
    }

    public func interactiveElement(at p: CGPoint) -> Element? {
        hit(runtime.root, p) { self.isInteractive($0) }?.0
    }

    func attachPlugins() {
        if !plugins.isEmpty {
            for p in plugins { p.detach(self) }
            plugins = []
            composer?.stop()
            composer = nil
            renderer.composer = nil
            hitTransforms = false
        }
        guard !LoomPlugins.factories.isEmpty else { return }
        let document = runtime.document
        for f in LoomPlugins.factories {
            if let p = f(self, document) { plugins.append(p) }
        }
        if plugins.count > 1, plugins.contains(where: { $0.renderOrder != 100 }) {
            plugins = plugins.enumerated().sorted { ($0.element.renderOrder, $0.offset) < ($1.element.renderOrder, $1.offset) }.map(\.element)
        }
        let transformers = plugins.filter { $0.needs.contains(.transforms) }.sorted { $0.transformOrder < $1.transformOrder }
        let hitters = plugins.filter { $0.needs.contains(.hitMapping) }.sorted { $0.transformOrder < $1.transformOrder }
        guard !transformers.isEmpty || !hitters.isEmpty else { return }
        let c = LoomTransformComposer(host: self, transformers: transformers.map { LoomTransformSource($0) }, hitters: hitters.map { LoomTransformSource($0) })
        composer = c
        renderer.composer = transformers.isEmpty ? nil : c
        hitTransforms = !hitters.isEmpty
    }

    public func pluginMovedLayers() {
        syncNativesAfterPluginMove()
    }

    public func pluginHasHostedViews(in root: Element) -> Bool {
        func belongs(_ element: Element) -> Bool {
            var ancestor: Element? = element
            while let current = ancestor {
                if current === root { return true }
                ancestor = current.parent
            }
            return false
        }
        return renderer.controls.values.contains(where: belongs)
            || renderer.sprites.values.contains(where: belongs)
            || renderer.scrolls.values.contains(where: belongs)
    }

    public func takeTouchedPanels3D() -> [Element] {
        guard !renderer.touchedPanels.isEmpty else { return [] }
        defer { renderer.touchedPanels.removeAll() }
        return renderer.touchedPanels
    }

    public var composesExtras: Bool {
        guard let c = composer else { return false }
        return c.tweenCount > 0 || c.transformers.count > 1
    }

    public func hasLocalTransform(_ e: Element) -> Bool {
        Renderer.localTransform(e, e.style, pose: false) != nil
    }
}

extension LoomTransformSource {
    init(_ plugin: LoomViewPlugin) {
        self.init(plugin: plugin, ownsPose: { plugin.ownsPose },
                  transform: { plugin.transform(for: $0).map { LoomTransform3D($0) } },
                  hitTransform: { plugin.hitTransform(for: $0).map { LoomTransform3D($0) } },
                  contentTransform: { plugin.contentTransform(for: $0) })
    }
}

extension LoomView: LoomTransformHost {
    static func localTransform(_ e: Element, _ s: ElementStyle, pose: Bool) -> LoomTransform3D? {
        Renderer.localTransform(e, s, pose: pose).map { LoomTransform3D($0) }
    }

    func setTransform(_ transform: LoomTransform3D, of e: Element) {
        e.appKitLayer?.setLoomTransformIfNeeded(.init(transform))
    }
}

extension LoomView: LoomHitPoseHost {
    static func localPose(_ e: Element) -> LoomTransform3D? {
        Renderer.localTransform(e, e.style, pose: true).map(LoomTransform3D.init)
    }
}
