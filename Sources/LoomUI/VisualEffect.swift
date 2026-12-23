import AppKit
import LoomCore

final class LoomMaterialLayer: CALayer {
    override func action(forKey event: String) -> CAAction? { NSNull() }
}

final class LoomGroupMask: CALayer {
    override init() {
        super.init()
        backgroundColor = CGColor(gray: 0, alpha: 1)
    }

    override init(layer: Any) {
        super.init(layer: layer)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func action(forKey event: String) -> CAAction? { NSNull() }
}

final class LoomGroupBand: CALayer {
    override func action(forKey event: String) -> CAAction? { NSNull() }
}

extension LoomRasterSpace {
    static func holdsDeepRaster(_ layer: CALayer, depth: Int = 0) -> Bool {
        if layer is ImageLayer, isDeep(layer.contents) { return true }
        guard depth < maxDeepRasterDepth else { return false }
        for s in layer.sublayers ?? [] where holdsDeepRaster(s, depth: depth + 1) { return true }
        return false
    }
}

extension LoomGlassTemplates {
    static var available: Bool = {
        #if arch(x86_64)
        return false
        #else
        return NSClassFromString("NSGlassEffectView") != nil
        #endif
    }()

    static func capture(_ key: LoomGlassKey) -> Data? {
        guard let cls = NSClassFromString("NSGlassEffectView") as? NSView.Type else { return nil }
        let rect = LoomGlassTemplatePlan.templateBounds
        let origin = (NSApp?.keyWindow?.screen ?? NSScreen.main)?.frame.origin ?? .zero
        let window = NSWindow(contentRect: rect.offsetBy(dx: origin.x, dy: origin.y), styleMask: [.borderless], backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.colorSpace = .sRGB
        let glass = cls.init(frame: rect)
        glass.setValue(LoomGlassTemplatePlan.templateCornerRadius, forKey: "cornerRadius")
        if #available(macOS 10.14, *) {
            glass.appearance = NSAppearance(named: key.dark ? .darkAqua : .aqua)
        }
        let adaptive = Selector(("set_adaptiveAppearance:"))
        if glass.responds(to: adaptive) {
            glass.setValue(LoomGlassTemplatePlan.adaptiveAppearanceValue(dark: key.dark), forKey: "_adaptiveAppearance")
        }
        if key.tint.count == 4 {
            glass.setValue(NSColor(srgbRed: key.tint[0], green: key.tint[1], blue: key.tint[2], alpha: key.tint[3]), forKey: "tintColor")
        }
        window.contentView = glass
        glass.layoutSubtreeIfNeeded()
        window.displayIfNeeded()
        defer { window.contentView = nil }
        guard let layer = glass.layer, let sdf = find(layer), let parts = sdf.sublayers, !parts.isEmpty else { return nil }
        strip(sdf)
        return try? NSKeyedArchiver.archivedData(withRootObject: Array(sdf.sublayers ?? []), requiringSecureCoding: false)
    }

    private static func find(_ l: CALayer) -> CALayer? {
        let name = NSStringFromClass(type(of: l))
        if LoomGlassTemplatePlan.isCustomSDFLayer(className: name) { return l }
        for s in l.sublayers ?? [] { if let f = find(s) { return f } }
        return nil
    }

    private static func strip(_ l: CALayer) {
        for s in l.sublayers ?? [] {
            if LoomGlassTemplatePlan.isPortalLayer(className: NSStringFromClass(type(of: s))) { s.removeFromSuperlayer() } else { strip(s) }
        }
    }
}

final class LoomGlassHostView: NSView {
    override var isFlipped: Bool { true }
    override func makeBackingLayer() -> CALayer { LoomGlassHostLayer() }
    override var wantsUpdateLayer: Bool { true }
    override func updateLayer() {}
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
    override func menu(for event: NSEvent) -> NSMenu? { nil }
    override func isAccessibilityElement() -> Bool { false }
    override func accessibilityChildren() -> [Any]? { nil }
}

extension NSView: GlassMountView {
    func prepareGlassLayer() -> CALayer? {
        if #available(macOS 14.0, *) { clipsToBounds = false }
        wantsLayer = true
        layer?.masksToBounds = false
        layerContentsRedrawPolicy = .never
        autoresizesSubviews = false
        return layer
    }
}

final class LoomHostedGlassSlot: GlassHostMount<NSView> {
    let glass: LoomHostedGlass
    let poolKey: String
    var spec: LoomGlassSpec?
    var backdrop = Value.null
    var cornerRadius: CGFloat = 0
    var size: CGSize = .zero
    var generation = -1
    weak var group: LoomGlassTier?
    weak var owner: CALayer?
    var placed: CGRect = .null
    var placedLayers: [CALayer] = []
    var pendingPlacement: (work: DispatchWorkItem, heldFrame: CGRect, pressAnchors: [ObjectIdentifier: CGPoint])?
    var refreshPlacement = false
    var pressTransform: CATransform3D?
    var placementPressScale: CGFloat = 1
    var placementPressAnchor: CGPoint = .zero
    var heldSize: CGSize?
    var settleGeneration = 0

    init(_ glass: LoomHostedGlass, poolKey: String) {
        self.glass = glass
        self.poolKey = poolKey
    }

    func mount(in renderer: Renderer, owner: LoomLayer) -> CALayer? {
        guard let view = renderer.hostView?.appKitView, let root = view.layer as? LoomRootLayer else { return nil }
        return mount(surface: glass.view, providesHost: glass.providesHost, wrapper: { LoomGlassHostView(frame: .zero) },
                     in: view, owner: owner) { root.pinned.insert(ObjectIdentifier($0)) }
    }

    func unmount(from root: LoomRootLayer?) {
        unmount { root?.pinned.remove(ObjectIdentifier($0)) }
    }
}

struct LoomMaterialKey: Hashable {
    let material: Int
    let dark: Bool
    let reduced: Bool
    let inactive: Bool
    let behindWindow: Bool

    init(material: Int, dark: Bool, reduced: Bool = LoomMaterialTemplates.reduceTransparency(), inactive: Bool = false, behindWindow: Bool = false) {
        self.material = material
        self.dark = dark
        self.reduced = reduced
        self.inactive = inactive
        self.behindWindow = behindWindow
    }

    var keepsWholeView: Bool { LoomMaterialTemplatePlan.keepsWholeView(inactive: inactive, behindWindow: behindWindow, isFull: LoomMaterialTemplates.isFull(material)) }

    var blendingMode: NSVisualEffectView.BlendingMode { behindWindow ? .behindWindow : .withinWindow }

    func with(inactive: Bool) -> LoomMaterialKey {
        LoomMaterialKey(material: material, dark: dark, reduced: reduced, inactive: inactive, behindWindow: behindWindow)
    }

    var withinWindow: LoomMaterialKey {
        LoomMaterialKey(material: material, dark: dark, reduced: reduced, inactive: inactive)
    }
}

enum LoomMaterialTemplates {
    static let side: CGFloat = LoomMaterialTemplatePlan.side
    static let kept: Set<String> = LoomMaterialTemplatePlan.keptFilters
    static var cache: [LoomMaterialKey: Data] = [:]
    static var fills: [LoomMaterialKey: CGColor] = [:]
    static var missing: Set<LoomMaterialKey> = []
    static var reduceTransparency: () -> Bool = { NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency }

    static let appearanceBasedRaw = LoomMaterialTemplatePlan.appearanceBasedRaw
    static let lightRaw = LoomMaterialTemplatePlan.lightRaw
    static let darkRaw = LoomMaterialTemplatePlan.darkRaw
    static let ultraDarkRaw = LoomMaterialTemplatePlan.ultraDarkRaw
    static let menuRaw = NSVisualEffectView.Material.menu.rawValue
    static let selectionRaw = NSVisualEffectView.Material.selection.rawValue

    static func material(_ name: String) -> NSVisualEffectView.Material? {
        let hudRaw: Int?
        if #available(macOS 10.14, *) { hudRaw = NSVisualEffectView.Material.hudWindow.rawValue } else { hudRaw = nil }
        return LoomMaterialTemplatePlan.materialRawValue(
            named: name,
            hudWindowRaw: hudRaw,
            titlebarRaw: NSVisualEffectView.Material.titlebar.rawValue,
            menuRaw: menuRaw,
            popoverRaw: NSVisualEffectView.Material.popover.rawValue,
            selectionRaw: selectionRaw
        ).flatMap(NSVisualEffectView.Material.init(rawValue:))
    }

    static func isFull(_ material: Int) -> Bool { LoomMaterialTemplatePlan.isFull(material: material, menuRaw: menuRaw, selectionRaw: selectionRaw) }

    static func data(_ key: LoomMaterialKey) -> Data? {
        if let d = cache[key] { return d }
        guard !key.reduced, !missing.contains(key) else { return nil }
        guard let data = capture(key) else {
            if missing.count >= 16 { missing.removeAll() }
            missing.insert(key)
            return nil
        }
        return data
    }

    static func fill(_ key: LoomMaterialKey) -> CGColor? {
        if let color = fills[key] { return color }
        guard let material = NSVisualEffectView.Material(rawValue: key.material) else { return nil }
        let rect = NSRect(x: 0, y: 0, width: side, height: side)
        let window = NSWindow(contentRect: rect, styleMask: [.borderless], backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance.loom(dark: key.dark)
        let view = NSVisualEffectView(frame: rect)
        view.wantsLayer = true
        view.material = material
        view.blendingMode = key.blendingMode
        view.state = key.inactive ? .inactive : .active
        window.contentView = view
        view.layoutSubtreeIfNeeded()
        view.displayIfNeeded()
        defer { window.contentView = nil }
        guard let layer = view.layer else { return nil }
        let space = LoomRasterSpace.sRGB
        var pixel = [UInt8](repeating: 0, count: 4)
        guard let ctx = CGContext(data: &pixel, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        ctx.translateBy(x: -side / 2, y: -side / 2)
        layer.render(in: ctx)
        guard let srgb = LoomMaterialTemplatePlan.unpremultipliedOpaqueSRGB(r: pixel[0], g: pixel[1], b: pixel[2], a: pixel[3]) else { return nil }
        let color = CGColor(colorSpace: space, components: [srgb.red, srgb.green, srgb.blue, srgb.alpha])
        if let color {
            if fills.count >= 16 { fills.removeAll() }
            fills[key] = color
        }
        return color
    }

    private static func capture(_ key: LoomMaterialKey) -> Data? {
        guard let material = NSVisualEffectView.Material(rawValue: key.material) else { return nil }
        let rect = NSRect(x: 0, y: 0, width: side, height: side)
        let window = NSWindow(contentRect: rect, styleMask: [.borderless], backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance.loom(dark: key.dark)
        let view = NSVisualEffectView(frame: rect)
        view.wantsLayer = true
        view.material = material
        view.blendingMode = key.blendingMode
        view.state = key.inactive ? .inactive : .active
        window.contentView = view
        view.layoutSubtreeIfNeeded()
        view.displayIfNeeded()
        defer { window.contentView = nil }
        if key.inactive {
            guard let group = view.layer?.sublayers?.first, let flat = group.sublayers?.filter({ type(of: $0) == CALayer.self }), !flat.isEmpty else { return nil }
            group.removeFromSuperlayer()
            group.autoresizingMask = []
            group.sublayers = flat
            for s in flat { s.autoresizingMask = [] }
            guard let data = try? NSKeyedArchiver.archivedData(withRootObject: group, requiringSecureCoding: false) else { return nil }
            if cache.count >= 16 { cache.removeAll() }
            cache[key] = data
            return data
        }
        guard let backdrop = find(view.layer) else {
            guard key.keepsWholeView, let flat = view.layer?.sublayers?.first else { return nil }
            return keep(flat, key)
        }
        if key.keepsWholeView, let group = backdrop.superlayer {
            return keep(group, key)
        }
        backdrop.filters = (backdrop.filters as? [NSObject])?.filter { kept.contains(String(describing: $0)) }
        backdrop.backgroundColor = nil
        backdrop.isOpaque = false
        backdrop.autoresizingMask = []
        backdrop.sublayers = nil
        backdrop.mask = nil
        guard let data = try? NSKeyedArchiver.archivedData(withRootObject: backdrop, requiringSecureCoding: false) else { return nil }
        if cache.count >= 16 { cache.removeAll() }
        cache[key] = data
        return data
    }

    private static func keep(_ group: CALayer, _ key: LoomMaterialKey) -> Data? {
        group.removeFromSuperlayer()
        group.autoresizingMask = []
        for s in group.sublayers ?? [] { s.autoresizingMask = [] }
        guard let data = try? NSKeyedArchiver.archivedData(withRootObject: group, requiringSecureCoding: false) else { return nil }
        if cache.count >= 16 { cache.removeAll() }
        cache[key] = data
        return data
    }

    private static func find(_ l: CALayer?) -> CALayer? {
        guard let l = l else { return nil }
        if NSStringFromClass(type(of: l)) == "CABackdropLayer" { return l }
        for s in l.sublayers ?? [] { if let f = find(s) { return f } }
        return nil
    }

    static func captured(_ key: LoomMaterialKey) -> Bool {
        key.reduced ? fills[key] != nil : cache[key] != nil
    }

    static func clone(_ key: LoomMaterialKey) -> CALayer? {
        for attempt in LoomMaterialTemplatePlan.cloneAttempts(inactive: key.inactive, behindWindow: key.behindWindow) {
            switch attempt {
            case .exact:
                if let layer = cloneExact(key) { return layer }
            case .activeVariant:
                if let layer = cloneExact(key.with(inactive: false)) { return layer }
            case .withinWindowVariant:
                return clone(key.withinWindow)
            }
        }
        return nil
    }

    private static func cloneExact(_ key: LoomMaterialKey) -> CALayer? {
        if key.reduced {
            guard let color = fill(key) else { return nil }
            let layer = LoomMaterialLayer()
            layer.backgroundColor = color
            layer.isOpaque = true
            return layer
        }
        guard let d = data(key) else { return nil }
        let u = try? NSKeyedUnarchiver(forReadingFrom: d)
        u?.requiresSecureCoding = false
        return u?.decodeObject(forKey: NSKeyedArchiveRootObjectKey) as? CALayer
    }
}

public enum LoomMaterialWarmup {
    public static func warm(_ name: String, dark: Bool, behindWindow: Bool = false) {
        guard let material = LoomMaterialTemplates.material(name) else { return }
        _ = LoomMaterialTemplates.data(LoomMaterialKey(material: material.rawValue, dark: dark, behindWindow: behindWindow))
    }
}

final class LoomMaterial {
    let root = LoomMaterialLayer()
    let tint = LoomMaterialLayer()
    private(set) var key: LoomMaterialKey?
    private(set) var backdrop: CALayer?
    var followsWindow = false
    var activeTint: CGColor?
    var inactiveTint: CGColor?
    private var size: CGSize = .zero
    private var radius: CGFloat = -1
    private var masks: (tint: LoomMaterialLayer, backdrop: LoomMaterialLayer)?
    private var host: LoomMaterialLayer?
    var scaledShapeMask = false

    init() {
        root.anchorPoint = .zero
        root.masksToBounds = true
        tint.anchorPoint = .zero
        root.addSublayer(tint)
    }

    private var full: Bool { key?.keepsWholeView ?? false }

    func configure(key: LoomMaterialKey, tint color: CGColor, inactiveTint flat: CGColor? = nil) {
        defer {
            let shown = key.inactive && LoomMaterialTemplates.captured(key) ? flat ?? color : color
            if tint.backgroundColor != shown { tint.backgroundColor = shown }
        }
        guard key != self.key else { return }
        self.key = key
        backdrop?.removeFromSuperlayer()
        backdrop = LoomMaterialTemplates.clone(key)
        if let b = backdrop {
            b.delegate = LoomActionlessDelegate.shared
            b.autoresizingMask = []
            b.anchorPoint = .zero
            b.frame = CGRect(origin: .zero, size: size)
            for s in full ? b.sublayers ?? [] : [] {
                s.delegate = LoomActionlessDelegate.shared
                s.anchorPoint = .zero
                s.frame = b.frame
            }
            (host ?? root).insertSublayer(b, at: 0)
        }
    }

    func setInactive(_ inactive: Bool) {
        guard followsWindow, let key, key.inactive != inactive else { return }
        let base = activeTint ?? tint.backgroundColor ?? LoomTheme.rgb(0, 0)
        configure(key: key.with(inactive: inactive), tint: base, inactiveTint: inactiveTint)
    }

    func layout(size: CGSize, radius: CGFloat, curve: LoomCurve?) {
        let r = max(0, min(radius, min(size.width, size.height) / 2))
        guard size != self.size || r != self.radius else { return }
        let animate = curve != nil && self.size != .zero
        self.size = size
        self.radius = r
        let rect = CGRect(origin: .zero, size: size)
        for l in [root, tint, backdrop, host, masks?.tint, masks?.backdrop].compactMap({ $0 }) + (full ? backdrop?.sublayers ?? [] : []) {
            if animate, let c = curve {
                l.add(c.animation(keyPath: "bounds", from: NSValue(rect: (l.presentation() ?? l).bounds)), forKey: "bounds")
            }
            l.frame = rect
        }
        if animate, let c = curve, root.cornerRadius != r {
            root.add(c.animation(keyPath: "cornerRadius", from: (root.presentation() ?? root).cornerRadius), forKey: "cornerRadius")
        }
        root.cornerRadius = r
    }

    func mask(_ image: CGImage?) {
        guard let image else {
            if masks != nil {
                tint.mask = nil
                host?.mask = nil
                masks = nil
            }
            if let h = host {
                if let b = backdrop { root.insertSublayer(b, at: 0) }
                h.removeFromSuperlayer()
                host = nil
            }
            return
        }
        let pair = masks ?? (LoomMaterialLayer(), LoomMaterialLayer())
        masks = pair
        let h: LoomMaterialLayer
        if let existing = host {
            h = existing
        } else {
            h = LoomMaterialLayer()
            h.anchorPoint = .zero
            h.frame = CGRect(origin: .zero, size: size)
            root.insertSublayer(h, below: tint)
            if let b = backdrop { h.addSublayer(b) }
            host = h
        }
        for m in [pair.tint, pair.backdrop] {
            if m.anchorPoint != .zero { m.anchorPoint = .zero }
            if m.bounds.size != size { m.frame = CGRect(origin: .zero, size: size) }
            if m.contentsGravity != .resizeAspect { m.contentsGravity = .resizeAspect }
            if (m.contents as AnyObject?) !== image { m.contents = image }
        }
        if tint.mask !== pair.tint { tint.mask = pair.tint }
        if h.mask !== pair.backdrop { h.mask = pair.backdrop }
    }

    func reset() {
        mask(nil)
        followsWindow = false
        activeTint = nil
        inactiveTint = nil
        scaledShapeMask = false
        if root.maskedCorners != LoomCornerRadii.all { root.maskedCorners = LoomCornerRadii.all }
        root.removeFromSuperlayer()
        root.removeAllAnimations()
        tint.removeAllAnimations()
        backdrop?.removeAllAnimations()
    }
}

enum LoomMaterialEdge {
    case template
    case material
    case layer

    init(_ backdrop: Value) {
        switch LoomSurfaceValues.field(backdrop, "edge")?.text {
        case "material": self = .material
        case "layer": self = .layer
        default: self = .template
        }
    }

    static func masksLayer(_ backdrop: Value) -> Bool {
        LoomMaterialEdge(backdrop) == .layer
    }
}

extension Renderer {
    func applyMaterial(_ l: LoomLayer, _ e: Element) {
        let v = e.style.backdrop
        guard let name = LoomSurfaceValues.field(v, "material")?.text, let material = LoomMaterialTemplates.material(name) else {
            if let m = l.surface?.material {
                recycleMaterial(m)
                l.surface?.material = nil
            }
            return
        }
        let dark: Bool
        switch LoomSurfaceValues.field(v, "appearance")?.text {
        case "dark": dark = true
        case "light": dark = false
        default: dark = theme.isDark
        }
        let follows = LoomSurfaceValues.field(v, "followsWindow")?.isTruthy == true
        let behind = LoomSurfaceValues.field(v, "blending")?.text == "behindWindow"
        let key = LoomMaterialKey(material: material.rawValue, dark: dark, inactive: follows && windowInactive, behindWindow: behind)
        let surface = l.surfaceIfNeeded()
        let m: LoomMaterial
        if let existing = surface.material {
            m = existing
        } else if var list = materialPool[key], let reused = list.popLast() {
            materialPool[key] = list.isEmpty ? nil : list
            m = reused
            surface.material = m
        } else {
            m = LoomMaterial()
            surface.material = m
        }
        if m.root.superlayer !== l { l.insertSublayer(m.root, at: 0) }
        if m.followsWindow != follows {
            m.followsWindow = follows
            if follows { followingMaterials.add(m) } else { followingMaterials.remove(m) }
        }
        let tintValue = LoomSurfaceValues.field(v, "tint") ?? .null
        let tint: CGColor
        if tintValue == .null, behind || LoomMaterialTemplates.isFull(material.rawValue) {
            tint = LoomTheme.rgb(0, 0)
        } else if let c = materialTint, c.value == tintValue, c.generation == themeGeneration {
            tint = c.color
        } else {
            tint = tintValue == .null ? LoomTheme.rgb(0, 0.2) : theme.color(ColorRef(tintValue), default: "clear")
            materialTint = (tintValue, themeGeneration, tint)
        }
        m.activeTint = tint
        m.inactiveTint = follows && tintValue == .null && !behind && !LoomMaterialTemplates.isFull(material.rawValue) ? LoomTheme.rgb(0, 0) : nil
        m.configure(key: key, tint: tint, inactiveTint: m.inactiveTint)
        m.root.loomCopyCornerCurve(from: l)
        let edge = LoomMaterialEdge(v)
        let corners = edge == .template ? LoomCornerRadii.all : l.modelMaskedCorners
        if m.root.maskedCorners != corners { m.root.maskedCorners = corners }
        m.layout(size: l.bounds.size, radius: edge == .template ? e.style.cornerRadius : l.modelCornerRadius, curve: l.animating ? l.curve : nil)
        m.mask(edge == .layer ? nil : Renderer.maskImage(e.style.mask, theme))
        if edge != .template, let shape = l.mask as? LoomPathLayer {
            if shape.contentsScale != l.contentsScale { shape.contentsScale = l.contentsScale }
            m.scaledShapeMask = true
        } else if m.scaledShapeMask {
            m.scaledShapeMask = false
            if let shape = l.mask as? LoomPathLayer, shape.contentsScale != 1 { shape.contentsScale = 1 }
        }
    }

    var metalGlassKeyWindow: Bool {
        guard let window = hostView?.appKitView?.window else { return true }
        return window.isKeyWindow || window.isMainWindow
    }

    var windowColorSpace: CGColorSpace? { hostView?.appKitView?.window?.colorSpace?.cgColorSpace }

    func setWindowInactive(_ inactive: Bool) {
        guard inactive != windowInactive else { return }
        windowInactive = inactive
        guard followingMaterials.count > 0 else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        for m in followingMaterials.allObjects { m.setInactive(inactive) }
        CATransaction.commit()
    }

    func recycleMaterial(_ m: LoomMaterial) {
        followingMaterials.remove(m)
        m.reset()
        guard let key = m.key, (materialPool[key]?.count ?? 0) < 16 else { return }
        materialPool[key, default: []].append(m)
    }
}

extension LoomView {
    func syncWindowMaterials() {
        renderer.setWindowInactive(window.map { !($0.isKeyWindow || ($0.isMainWindow && NSApplication.shared.isActive) || !$0.canBecomeKey) } ?? false)
    }
}

enum LoomWindowActivity {
    static func follow(_ window: LoomHostWindow?, insteadOf previous: LoomHostWindow?, for view: LoomView) {
        if shared.follow(window as? NSWindow, insteadOf: previous as? NSWindow, for: view) {
            view.renderer.refreshMetalGlassKeyState()
        }
    }

    static let shared = LoomWindowActivityObserver<NSWindow, LoomView>(
        windowOfView: { $0.window },
        changes: [
            NSWindow.didBecomeKeyNotification: .key,
            NSWindow.didResignKeyNotification: .key,
            NSWindow.didBecomeMainNotification: .main,
            NSWindow.didResignMainNotification: .main,
            NSApplication.didBecomeActiveNotification: .application,
            NSApplication.didResignActiveNotification: .application,
            NSWindow.didChangeOcclusionStateNotification: .occlusion
        ]
    ) { view, change in
        if change.affectsGlass { view.renderer.refreshMetalGlassKeyState() }
        switch change {
        case .key:
            view.windowKeyChanged()
        case .main, .application:
            view.syncWindowMaterials()
        case .occlusion:
            view.renderer.dustFrozen = view.freezesWindowParticles
            guard LoomView.nativeEmojiPlayback || view.renderer.playsInBackgroundWindow else {
                view.renderer.updateHostedVisibility()
                return
            }
            view.refreshInlinePlayback()
        }
    }

    static let occlusionChange = NSWindow.didChangeOcclusionStateNotification
}

extension LoomFont {
    var hasItalicDescriptor: Bool { native.fontDescriptor.symbolicTraits.contains(.italic) }
}

extension LoomTheme {
    static var genericRGB: CGColorSpace? { NSColorSpace.genericRGB.cgColorSpace }

    public static func systemColors(dark: Bool) -> [String: CGColor] {
        let named: [String: NSColor] = LoomThemeBackendPolicy.systemColors(
            blue: .systemBlue, teal: .systemTeal, orange: .systemOrange, yellow: .systemYellow
        )
        var resolved: [String: CGColor] = [:]
        func resolve() {
            for (name, color) in named { resolved[name] = (color.usingColorSpace(.sRGB) ?? color).cgColor }
        }
        guard #available(macOS 10.14, *),
              let appearance = NSAppearance(named: LoomThemeBackendPolicy.appearance(dark: dark, lightName: .aqua, darkName: .darkAqua)) else {
            resolve()
            return resolved
        }
        if #available(macOS 11.0, *) {
            appearance.performAsCurrentDrawingAppearance(resolve)
        } else {
            let saved = NSAppearance.current
            NSAppearance.current = appearance
            resolve()
            NSAppearance.current = saved
        }
        return resolved
    }

    static func deviceRGB(_ c: CGColor) -> CGColor? {
        NSColor(cgColor: c)?.usingColorSpace(.deviceRGB)?.cgColor
    }

    static func brightness(_ c: CGColor, _ amount: CGFloat) -> CGColor? {
        guard let color = NSColor(cgColor: c)?.usingColorSpace(.deviceRGB) else { return nil }
        var hue: CGFloat = 0, saturation: CGFloat = 0, brightness: CGFloat = 0, alpha: CGFloat = 0
        color.getHue(&hue, saturation: &saturation, brightness: &brightness, alpha: &alpha)
        return NSColor(hue: hue, saturation: saturation,
                       brightness: LoomThemeBackendPolicy.brightness(brightness, amount: amount), alpha: alpha).cgColor
    }
}

public extension NSView {
    func snapshotBitmap(in region: CGRect) -> NSBitmapImageRep? {
        guard let rep = bitmapImageRepForCachingDisplay(in: region) else { return nil }
        cacheDisplay(in: region, to: rep)
        return rep
    }

    func snapshot(in region: CGRect) -> NSImage? {
        guard let rep = snapshotBitmap(in: region) else { return nil }
        let image = NSImage(size: region.size)
        image.addRepresentation(rep)
        return image
    }

    func snapshotLayers() -> CGImage? {
        guard let layer else { return nil }
        let scale = backingScaleFactor
        let size = CGSize(width: (bounds.width * scale).rounded() / scale, height: (bounds.height * scale).rounded() / scale)
        return LoomRaster.image(in: CGRect(origin: .zero, size: size), scale: scale) { context in
            displayLayersForSnapshot()
            layer.render(in: context)
        }
    }

    private func displayLayersForSnapshot() {
        layer?.setNeedsDisplay()
        layer?.displayIfNeeded()
        subviews.forEach { $0.displayLayersForSnapshot() }
    }

    var backingScaleFactor: CGFloat {
        window == nil ? System.backingScale : convertToBacking(CGSize(width: 1, height: 1)).width
    }

    var background: CGColor {
        get {
            if let view = self as? LoomBackgroundColorView {
                return view.backgroundColor
            }
            return layer?.backgroundColor ?? .white
        }
        set {
            if let view = self as? LoomBackgroundColorView {
                view.backgroundColor = newValue
            } else {
                layer?.backgroundColor = newValue
            }
        }
    }
}

enum VoiceBlobFrame {
    static func scheduleStart(_ flush: @escaping () -> Void) {
        if !LoomFrameCommit.inNextFrame(flush) { DispatchQueue.main.async(execute: flush) }
    }
}

extension FireTimerLayer.Palette {
    static func components(_ color: CGColor) -> SIMD4<Double>? {
        guard let n = NSColor(cgColor: color)?.usingType(.componentBased), n.numberOfComponents >= 3 else { return nil }
        return SIMD4(Double(n.redComponent), Double(n.greenComponent), Double(n.blueComponent), Double(n.alphaComponent))
    }
}

extension StoryRingLayer {
    var ringLayer: CALayer { layers.ring }
}

#if (DEBUG || LOOM_BENCH) && os(macOS)
extension LoomGPUIOverlay {
    func showUnsupportedBorder() {
        borderColor = NSColor.magenta.cgColor
        borderWidth = 2
    }
}

struct GPUIMirrorLayers {
    let model: CALayer
    var shown: CALayer

    init(_ layer: CALayer) {
        model = layer
        shown = layer
    }

    var filterName: String? {
        model.compositingFilter.map { ($0 as? String) ?? ($0 as? CIFilter)?.name ?? "" }
    }

    var motionReach: LoomMotionReach {
        LoomMotionReach((model.animationKeys() ?? []).lazy.map { LoomMotionTrack(self.model.animation(forKey: $0)) })
    }
}

struct GPUILayerCorners {
    let radius: CGFloat
    let mask: CACornerMask
    let isContinuous: Bool

    init(_ layer: CALayer, radius: CGFloat) {
        self.radius = radius
        mask = radius > 0 ? layer.maskedCorners : CACornerMask(rawValue: 15)
        isContinuous = radius > 0 && layer.loomContinuousCorners
    }
}

extension GPUILayerState {
    convenience init(_ layer: CALayer, colors: GPUIColors) {
        self.init(layers: GPUIMirrorLayers(layer), colors: colors)
    }

    var layer: CALayer { layers.model }
    var shown: CALayer { layers.shown }
    var maskedCorners: CACornerMask { corners.mask }
}

extension GPUILayerGeometry {
    init(_ layer: CALayer, isTransformLayer: Bool) {
        self.init()
        bounds = layer.bounds
        anchor = layer.anchorPoint
        position = layer.position
        zPosition = layer.zPosition
        isFlipped = layer.isGeometryFlipped
        self.isTransformLayer = isTransformLayer
        transform = LoomTransform3D(layer.transform)
        sublayerTransform = LoomTransform3D(layer.sublayerTransform)
        let plain = transformIsIdentity && sublayerTransformIsIdentity && !isTransformLayer
        anchorZ = plain ? 0 : layer.anchorPointZ
        isDoubleSided = plain || layer.isDoubleSided
    }
}

final class GPUILayerContents {
    let value: AnyObject
    let image: CGImage?
    let isSurface: Bool
    let rect: CGRect
    let center: CGRect
    let gravity: LoomGravity
    let scale: CGFloat
    var isPrepared = false
    var isRastered = false

    var fills: Bool { gravity == .resize }

    struct Surface {
        fileprivate let value: IOSurface
        var generation: UInt64 { UInt64(value.seed) + 1 }
        var pixels: CGSize { CGSize(width: value.width, height: value.height) }
    }

    var surface: Surface? {
        guard isSurface, let surface = value as? IOSurface else { return nil }
        return Surface(value: surface)
    }

    var imageSize: CGSize? { (value as? NSImage)?.size }

    init?(_ shown: CALayer, model: CALayer) {
        guard var value = shown.contents as AnyObject? else { return nil }
        if shown !== model, CFGetTypeID(value) != CGImage.typeID, let own = model.contents as AnyObject? { value = own }
        self.value = value
        if CFGetTypeID(value) == CGImage.typeID {
            image = (value as! CGImage)
            isSurface = false
        } else {
            image = nil
            isSurface = value is IOSurface
        }
        rect = shown.contentsRect
        center = shown.contentsCenter
        gravity = LoomGravity(shown.contentsGravity)
        scale = shown.contentsScale
    }

    func render(in context: CGContext, size: CGSize) {
        let canvas = CALayer()
        canvas.bounds = CGRect(origin: .zero, size: size)
        canvas.contents = value
        canvas.render(in: context)
    }
}

extension CALayer {
    var mirrorSource: String {
        let name = String(describing: type(of: self))
        guard name == "CALayer" || name == "LoomLayer", let parent = superlayer else { return name }
        return name + "<" + String(describing: type(of: parent))
    }
}

extension GPUIMirrorResources {
    func picture(_ image: CGImage, in layer: CALayer) -> Shown? { picture(image, from: layer.mirrorSource) }
}

extension LoomMotionTrack {
    init(_ animation: CAAnimation?) {
        guard let animation = animation as? CAPropertyAnimation, let path = animation.keyPath, animation.valueFunction == nil else {
            self = .unknown
            return
        }
        self.init(path: path,
                  scales: { Self.values(animation, as: NSNumber.self)?.map { CGFloat($0.doubleValue) } },
                  points: { Self.values(animation, as: CGPoint.self) })
    }

    private static func values<T>(_ animation: CAPropertyAnimation, as type: T.Type) -> [T]? {
        guard !animation.isAdditive, !animation.isCumulative, staysBetween(animation.timingFunction) else { return nil }
        let values: [Any?]
        if let frames = animation as? CAKeyframeAnimation {
            guard frames.path == nil, frames.calculationMode == .linear || frames.calculationMode == .discrete,
                  let all = frames.values, !all.isEmpty, frames.timingFunctions?.allSatisfy(staysBetween) ?? true else { return nil }
            values = all
        } else if let basic = animation as? CABasicAnimation, !(basic is CASpringAnimation), basic.byValue == nil {
            values = [basic.fromValue, basic.toValue]
        } else {
            return nil
        }
        let typed = values.compactMap { $0 as? T }
        return typed.count == values.count ? typed : nil
    }

    private static func staysBetween(_ function: CAMediaTimingFunction?) -> Bool {
        guard let function else { return true }
        var first: [Float] = [0, 0], second: [Float] = [0, 0]
        function.getControlPoint(at: 1, values: &first)
        function.getControlPoint(at: 2, values: &second)
        return curveStaysBetweenItsEnds(first[1], second[1])
    }
}
#endif

extension LoomView {
    @_spi(LoomTools) public func snapshotPNG(scale: CGFloat, drawsNativeControls: Bool = false) -> Data? {
        snapshotImage(scale: scale, drawsNativeControls: drawsNativeControls).flatMap { NSBitmapImageRep(cgImage: $0).representation(using: .png, properties: [:]) }
    }

    @_spi(LoomTools) public func snapshotImage(scale: CGFloat, drawsNativeControls: Bool = false, space: CGColorSpace = LoomRasterSpace.sRGB) -> CGImage? {
        let size = bounds.size
        guard let (w, h, scale) = AutomationSnapshotPlan.viewPixels(size: size, scale: scale) else { return nil }
        guard let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        ctx.setFillColor(theme.color(nil, default: "background"))
        ctx.fill(CGRect(x: 0, y: 0, width: w, height: h))
        ctx.scaleBy(x: scale, y: scale)
        if content.isGeometryFlipped == false && isFlipped {
            ctx.translateBy(x: 0, y: size.height)
            ctx.scaleBy(x: 1, y: -1)
        }
        CATransaction.flush()
        if !renderer.metalGlass.isEmpty {
            renderer.drawMetalGlass(still: true)
            CATransaction.flush()
        }
        if LoomMetalGlass.enabled {
            LoomMetalLens.drawAll()
            CATransaction.flush()
        }
        belowView?.content.render(in: ctx)
        let reordered = LoomView.orderSublayersByZPosition(content)
        content.render(in: ctx)
        if !reordered.isEmpty {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            for (layer, sublayers) in reordered { layer.sublayers = sublayers }
            CATransaction.commit()
        }
        var raisedViews: [NSView] = []
        if let raisedView { raisedViews.append(raisedView) }
        for container in mediaContainers.values where container.superview === self {
            if let raised = container.document.raised, raised.superview === container.document { raisedViews.append(raised) }
        }
        for v in scrollRaisedViews.values {
            if let container = v.superview?.superview, container.superview === self { raisedViews.append(v) }
        }
        if drawsNativeControls { drawNativeControls(in: ctx, scale: scale) { view in !raisedViews.contains { view.isDescendant(of: $0) } } }
        if let raisedView {
            raisedView.content.render(in: ctx)
            if drawsNativeControls { drawNativeControls(in: ctx, scale: scale) { $0.isDescendant(of: raisedView) } }
        }
        for container in mediaContainers.values where container.superview === self {
            guard let raised = container.document.raised, raised.superview === container.document else { continue }
            let origin = CGPoint(x: container.frame.minX + container.document.frame.minX, y: container.frame.minY + container.document.frame.minY)
            ctx.saveGState()
            ctx.clip(to: container.frame)
            ctx.translateBy(x: origin.x, y: origin.y)
            raised.content.render(in: ctx)
            ctx.restoreGState()
            if drawsNativeControls { drawNativeControls(in: ctx, scale: scale) { $0.isDescendant(of: raised) } }
        }
        for v in scrollRaisedViews.values {
            guard let container = v.superview?.superview, container.superview === self else { continue }
            let origin = v.convert(CGPoint.zero, to: self)
            ctx.saveGState()
            ctx.clip(to: container.frame)
            ctx.translateBy(x: origin.x, y: origin.y)
            v.content.render(in: ctx)
            ctx.restoreGState()
            if drawsNativeControls { drawNativeControls(in: ctx, scale: scale) { $0.isDescendant(of: v) } }
        }
        return ctx.makeImage()
    }

    private func drawNativeControls(in ctx: CGContext, scale: CGFloat, where included: (NSView) -> Bool) {
        let flippedSpace = content.isGeometryFlipped == false && isFlipped
        var seen = Set<ObjectIdentifier>()
        let views = natives.values.map(\.view) + fields.values.map { $0 as NSView }
        for view in views where included(view) && seen.insert(ObjectIdentifier(view)).inserted {
            guard !view.isHiddenOrHasHiddenAncestor, view.alphaValue > 0, view.isDescendant(of: self), view.bounds.width > 0, view.bounds.height > 0 else { continue }
            let visible = view.visibleRect
            guard !visible.isEmpty, let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int((view.bounds.width * scale).rounded(.up)),
                                                               pixelsHigh: Int((view.bounds.height * scale).rounded(.up)), bitsPerSample: 8, samplesPerPixel: 4,
                                                               hasAlpha: true, isPlanar: false, colorSpaceName: .calibratedRGB, bytesPerRow: 0, bitsPerPixel: 0)
            else { continue }
            rep.size = view.bounds.size
            view.cacheDisplay(in: view.bounds, to: rep)
            guard let image = rep.cgImage else { continue }
            let frame = view.convert(view.bounds, to: self)
            let clip = view.convert(visible, to: self)
            ctx.saveGState()
            ctx.clip(to: clip)
            ctx.setAlpha(view.alphaValue)
            if flippedSpace == view.isFlipped {
                ctx.translateBy(x: frame.minX, y: frame.maxY)
                ctx.scaleBy(x: 1, y: -1)
                ctx.draw(image, in: CGRect(origin: .zero, size: frame.size))
            } else {
                ctx.draw(image, in: frame)
            }
            ctx.restoreGState()
        }
    }
    @_spi(LoomTools) public func automationKey(_ name: String) -> Bool {
        guard let chord = LoomKeyChord(name) else { return false }
        guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: NSEvent.ModifierFlags(rawValue: chord.modifiers.rawValue), timestamp: 0,
                                          windowNumber: window?.windowNumber ?? 0, context: nil, characters: chord.characters,
                                          charactersIgnoringModifiers: chord.characters, isARepeat: false, keyCode: chord.keyCode) else { return false }
        keyDown(with: event)
        return true
    }
}

public struct AssistantDropTarget {
    public let id: String
    public let zone: AssistantContextZone
    public let chipLabel: String
    public let title: String
    public let symbol: String
    public let highlightRectInWindow: NSRect
    public let cornerRadius: CGFloat
    public weak var view: NSView?
    public weak var window: NSWindow?
    public let conversationKey: String?
    public let contextSummary: () -> String?
    public let metadata: [String: String]

    public var chipTitle: String {
        AssistantContextPolicy.chipTitle(chipLabel)
    }

    public var highlightRectInScreen: NSRect? {
        guard let window, !highlightRectInWindow.isEmpty else { return nil }
        return window.convertToScreen(highlightRectInWindow)
    }

    public init(
        id: String,
        zone: AssistantContextZone,
        chipLabel: String,
        title: String,
        symbol: String? = nil,
        highlightRectInWindow: NSRect,
        cornerRadius: CGFloat = 10,
        view: NSView?,
        window: NSWindow? = nil,
        conversationKey: String? = nil,
        metadata: [String: String] = [:],
        contextSummary: @escaping () -> String?
    ) {
        self.id = id
        self.zone = zone
        self.chipLabel = chipLabel
        self.title = title
        self.symbol = AssistantContextPolicy.defaultSymbol(symbol, for: zone)
        self.highlightRectInWindow = highlightRectInWindow
        self.cornerRadius = cornerRadius
        self.view = view
        self.window = window ?? view?.window
        self.conversationKey = conversationKey
        self.metadata = metadata
        self.contextSummary = contextSummary
    }
}

public protocol AssistantContextProviding: AnyObject {
    func assistantContextTarget(atWindowPoint point: NSPoint) -> AssistantDropTarget?
    func assistantDefaultContextTarget() -> AssistantDropTarget?
}

public extension AssistantContextProviding {
    func assistantDefaultContextTarget() -> AssistantDropTarget? {
        nil
    }
}

public final class AssistantContextAttachmentBox: NSObject {
    weak var provider: (any AssistantContextProviding)?

    init(_ provider: any AssistantContextProviding) {
        self.provider = provider
    }
}

private var assistantContextProviderAssociationKey: UInt8 = 0

public extension NSView {
    var assistantContextProvider: (any AssistantContextProviding)? {
        get {
            (objc_getAssociatedObject(self, &assistantContextProviderAssociationKey) as? AssistantContextAttachmentBox)?.provider
        }
        set {
            objc_setAssociatedObject(
                self,
                &assistantContextProviderAssociationKey,
                newValue.map(AssistantContextAttachmentBox.init),
                .OBJC_ASSOCIATION_RETAIN_NONATOMIC
            )
        }
    }
}

public enum AssistantContextResolver {
    public static var windowProviders: [(NSWindow, NSPoint) -> AssistantDropTarget?] = []

    public static func resolve(in window: NSWindow, atWindowPoint point: NSPoint) -> AssistantDropTarget? {
        if let content = window.contentView {
            let hitPoint = content.superview.map { $0.convert(point, from: nil) } ?? content.convert(point, from: nil)
            var current = content.hitTest(hitPoint)
            while let view = current {
                if let provider = view as? AssistantContextProviding,
                   let target = provider.assistantContextTarget(atWindowPoint: point) {
                    return target
                }
                if let attached = view.assistantContextProvider,
                   let target = attached.assistantContextTarget(atWindowPoint: point) {
                    return target
                }
                if let responder = view.nextResponder as? AssistantContextProviding,
                   let target = responder.assistantContextTarget(atWindowPoint: point) {
                    return target
                }
                current = view.superview
            }
            if let target = resolveInSubtree(content, atWindowPoint: point) {
                return target
            }
        }
        if let provider = window as? AssistantContextProviding,
           let target = provider.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        if let provider = window.windowController as? AssistantContextProviding,
           let target = provider.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        if let provider = window.contentViewController as? AssistantContextProviding,
           let target = provider.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        if let content = window.contentView, let provider = content as? AssistantContextProviding,
           let target = provider.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        for provider in windowProviders {
            if let target = provider(window, point) {
                return target
            }
        }
        return nil
    }

    private static func resolveInSubtree(_ view: NSView, atWindowPoint point: NSPoint) -> AssistantDropTarget? {
        guard !view.isHidden, AssistantContextPolicy.isVisibleAlpha(view.alphaValue) else { return nil }
        let local = view.convert(point, from: nil)
        guard view.bounds.contains(local) else { return nil }
        for child in view.subviews.reversed() {
            if let found = resolveInSubtree(child, atWindowPoint: point) {
                return found
            }
        }
        if let provider = view as? AssistantContextProviding,
           let target = provider.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        if let attached = view.assistantContextProvider,
           let target = attached.assistantContextTarget(atWindowPoint: point) {
            return target
        }
        return nil
    }
}

extension LoomScreenReport {
    static func isSecureInput(_ view: NSView) -> Bool {
        if view is NSSecureTextField {
            return true
        }
        if let field = view as? NSTextField, field.cell is NSSecureTextFieldCell {
            return true
        }
        if let input = view as? NSTextView, let owner = input.delegate as? NSView, owner !== input, isSecureInput(owner) {
            return true
        }
        return view.accessibilitySubrole() == .secureTextField
    }

    public static func visibleTexts(in root: NSView, skipping: [NSView] = [], limit: Int = 120) -> [String] {
        var result: [String] = []
        var seen = Set<String>()
        func walk(_ view: NSView) {
            guard result.count < limit, !view.isHidden, AssistantContextPolicy.isVisibleAlpha(view.alphaValue), !skipping.contains(where: { $0 === view }), view.convert(view.bounds, to: root).intersects(root.bounds) else {
                return
            }
            guard !isSecureInput(view) else {
                return
            }
            var text: String?
            if let label = view as? LoomAttributedText {
                text = label.displayedText
            } else if let loom = view as? LoomView, loom.trust == .app,
                      let state = loom.runtime.document.meta["agentVisibleTextState"]?.asString {
                text = loom.runtime.value(of: state)?.asString
            } else if let field = view as? NSTextField {
                text = field.stringValue
            } else if let input = view as? NSTextView {
                text = input.string
            }
            AssistantContextPolicy.appendVisibleText(text, into: &result, seen: &seen, limit: limit)
            view.subviews.forEach(walk)
        }
        walk(root)
        return result
    }
}
