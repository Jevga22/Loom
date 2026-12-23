import AppKit
import LoomGeometry
import LoomCore
@_exported import struct LoomCore.LoomMenuEntry
@_exported import struct LoomCore.LoomMenuMotion
@_exported import enum LoomCore.LoomMenuNavigation

public final class LoomMenuShadowLayer: CALayer {
    static let inset = LoomMenuPlacement.shadowInset

    private let shadow = CALayer()
    private let cutout = CAShapeLayer()

    public init(radius: CGFloat, opacity: Float, drop: CGFloat = 0) {
        super.init()
        shadow.shadowColor = CGColor(gray: 0, alpha: 1)
        shadow.shadowOpacity = opacity
        shadow.shadowRadius = radius
        shadow.shadowOffset = CGSize(width: 0, height: drop)
        cutout.fillRule = .evenOdd
        mask = cutout
        addSublayer(shadow)
    }

    public override init(layer: Any) {
        super.init(layer: layer)
    }

    public required init?(coder: NSCoder) { nil }

    func animateOutline(_ frames: [CGRect], radius: CGFloat, times: [NSNumber], duration: Double) {
        let paths = frames.map { rect in
            let corner = LoomMenuPanelLayout.corner(radius, in: rect)
            return CGPath(roundedRect: rect, cornerWidth: corner, cornerHeight: corner, transform: nil)
        }
        let masks = paths.map { shape -> CGPath in
            let path = CGMutablePath()
            path.addRect(cutout.bounds)
            path.addPath(shape, transform: CGAffineTransform(translationX: shadow.frame.minX, y: shadow.frame.minY))
            return path
        }
        shadow.add(LoomMenuPanel.keyframe("shadowPath", paths, times, duration), forKey: "unfold")
        cutout.add(LoomMenuPanel.keyframe("path", masks, times, duration), forKey: "unfold")
    }

    public func update(shape: CGPath, in bounds: CGRect) {
        let inset = LoomMenuShadowLayer.inset
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        frame = bounds.insetBy(dx: -inset, dy: -inset)
        cutout.frame = self.bounds
        let path = CGMutablePath()
        path.addRect(self.bounds)
        path.addPath(shape, transform: CGAffineTransform(translationX: inset - bounds.minX, y: inset - bounds.minY))
        cutout.path = path
        shadow.frame = NSRect(x: inset, y: inset, width: bounds.width, height: bounds.height)
        shadow.shadowPath = shape.copy(using: [CGAffineTransform(translationX: -bounds.minX, y: -bounds.minY)])
        CATransaction.commit()
    }
}

public final class LoomMenuPanel: LoomPresentationSlot {
    public static let identifier = NSUserInterfaceItemIdentifier("loom.menu.panel")

    public enum Backdrop: Equatable {
        case glass
        case blur
        case veil
    }

    public static let cornerRadius: CGFloat = 12
    public static let appearScale: CGFloat = 0.42
    public static let submenuAppearScale: CGFloat = 0.55
    public static let fadeDuration: Double = 0.2
    public static var motion: LoomMenuMotion?

    static var dismissDuration: Double { motion?.hide ?? fadeDuration }
    static var dismissTiming: CAMediaTimingFunction? { motion?.hide == nil ? nil : CAMediaTimingFunction(name: .linear) }

    public struct Shadow: Equatable {
        public var radius: CGFloat
        public var opacity: Float
        public var drop: CGFloat

        public init(radius: CGFloat, opacity: Float, drop: CGFloat = 0) {
            self.radius = radius
            self.opacity = opacity
            self.drop = drop
        }

        public static let menu = Shadow(radius: 8, opacity: 0.2)
        public static let glassMenu = Shadow(radius: 8, opacity: 0.32, drop: 3)
    }

    public static var supportsGlass: Bool {
        glassClass != nil
    }

    private static var glassClass: NSView.Type? {
        #if arch(x86_64)
        return nil
        #else
        guard let cls = NSClassFromString("NSGlassEffectView") as? NSView.Type else { return nil }
        let setters = ["setStyle:", "setCornerRadius:", "setTintColor:", "setContentView:"]
        return setters.allSatisfy { cls.instancesRespond(to: NSSelectorFromString($0)) } ? cls : nil
        #endif
    }

    public let content: NSView
    public let backdrop: Backdrop
    public let radius: CGFloat
    private let effect: NSView?
    private let glassClip: NSView?
    private let fill = LoomLayerSlot(interactive: true).view
    private let contentHost: NSView?
    private let shadowLayer: LoomMenuShadowLayer?
    private let rimLayer = CALayer()
    private let hairlineLayer = CALayer()
    private let hasRim: Bool

    public var materialView: NSView? { effect }

    public var clipsContentHitsToReveal = false

    public var bodyRect: NSRect? {
        didSet {
            if oldValue != bodyRect { relayout() }
        }
    }

    public var backdropRect: NSRect? {
        didSet {
            if oldValue != backdropRect { relayout() }
        }
    }

    public init(content: NSView, backdrop: Backdrop, dark: Bool, fill color: CGColor, glassTint: CGColor? = nil, scale: CGFloat = 2, cornerRadius: CGFloat = LoomMenuPanel.cornerRadius, rim: Bool = true, shadow: Shadow? = .menu, glassHostsContent: Bool = true, rasterizesVeil: Bool = true) {
        self.content = content
        self.radius = cornerRadius
        self.hasRim = rim
        self.shadowLayer = shadow.map { LoomMenuShadowLayer(radius: $0.radius, opacity: $0.opacity, drop: $0.drop) }
        var backdrop = backdrop
        var glass: NSView?
        if backdrop == .glass {
            glass = LoomMenuPanel.makeGlass(cornerRadius: cornerRadius)
            if glass == nil { backdrop = .blur }
            if let glassTint { glass?.setValue(glassTint.native, forKey: "tintColor") }
        }
        self.backdrop = backdrop
        let appearance = NSAppearance.loom(dark: dark)
        switch backdrop {
        case .glass:
            effect = glass
        case .blur:
            let visual = NSVisualEffectView(frame: .zero)
            visual.wantsLayer = true
            visual.state = .active
            visual.blendingMode = .behindWindow
            visual.material = .menu
            visual.autoresizingMask = []
            effect = visual
        case .veil:
            effect = nil
        }
        effect?.appearance = appearance
        glassClip = backdrop == .glass ? LoomLayerSlot(interactive: true).view : nil
        contentHost = backdrop == .glass && glassHostsContent ? LoomLayerSlot(interactive: true).view : nil
        super.init(frame: .zero)
        route = { [weak self] hit, point in
            guard let self else { return hit }
            guard self.clipsContentHitsToReveal, hit === self.content || hit.isDescendant(of: self.content) else { return hit }
            let local = self.view.convert(point, from: self.view.superview)
            switch LoomMenuPanelLayout.hit(at: local, body: self.bodyRect, backdrop: self.backdropRect, glass: self.backdrop == .glass,
                                           revealed: self.content.layer?.mask?.presentation()?.frame.contains(self.content.convert(local, from: self.view)) != false) {
            case .content:
                return hit
            case .panel:
                return self.view
            case .siblings:
                for sibling in self.view.subviews.reversed() where sibling !== self.content && !self.content.isDescendant(of: sibling) {
                    if let fallback = sibling.hitTest(local) { return fallback }
                }
                return self.view
            }
        }
        view.identifier = Self.identifier
        view.autoresizesSubviews = false
        fill.autoresizesSubviews = false
        glassClip?.autoresizesSubviews = false
        contentHost?.autoresizesSubviews = false
        fill.layer?.isOpaque = false
        fill.layer?.backgroundColor = color
        if let effect, let glassClip {
            glassClip.wantsLayer = true
            glassClip.layer?.cornerRadius = cornerRadius
            if #available(macOS 10.15, *) { glassClip.layer?.cornerCurve = .continuous }
            glassClip.layer?.masksToBounds = true
            glassClip.addSubview(effect)
            view.addSubview(glassClip)
        } else if let effect {
            view.addSubview(effect)
        }
        if let contentHost, let effect {
            contentHost.wantsLayer = true
            contentHost.addSubview(fill)
            contentHost.addSubview(content)
            effect.setValue(contentHost, forKey: "contentView")
        } else {
            view.addSubview(fill)
            view.addSubview(content)
        }
        guard let layer else { return }
        if let shadowLayer { layer.insertSublayer(shadowLayer, at: 0) }
        if rim {
            rimLayer.borderWidth = 1
            hairlineLayer.borderWidth = 0.5
            rimLayer.borderColor = CGColor(gray: 1, alpha: dark ? 0.1 : 0.5)
            hairlineLayer.borderColor = CGColor(gray: 0, alpha: dark ? 0.85 : 0.2)
            for sub in [rimLayer, hairlineLayer] {
                sub.cornerRadius = cornerRadius
                if #available(macOS 10.15, *) { sub.cornerCurve = .continuous }
                sub.zPosition = 1
                layer.addSublayer(sub)
            }
        }
        layer.isOpaque = false
        layer.shouldRasterize = backdrop == .veil && rasterizesVeil
        if backdrop != .glass { layer.rasterizationScale = scale }
        for sub in [layer, effect is NSVisualEffectView ? effect?.layer : nil, fill.layer, content.layer] {
            sub?.cornerRadius = cornerRadius
            if #available(macOS 10.15, *) { sub?.cornerCurve = .continuous }
        }
        layer.masksToBounds = false
        if #available(macOS 14.0, *) { view.clipsToBounds = false }
        if effect is NSVisualEffectView { effect?.layer?.masksToBounds = true }
        if backdrop != .glass || contentHost == nil {
            for sub in [fill.layer, content.layer, rimLayer, hairlineLayer] { sub?.masksToBounds = true }
        }
        layer.backgroundColor = CGColor(gray: 0, alpha: 0.001)
    }

    override func resize(from previous: CGSize) { relayout() }

    private func relayout() {
        let layout = LoomMenuPanelLayout(bounds: bounds, body: bodyRect, backdrop: backdropRect,
                                         clipsBackdrop: glassClip != nil, hostsContent: contentHost != nil)
        let shape = layout.shape
        glassClip?.frame = layout.backdrop
        effect?.frame = layout.effect
        contentHost?.frame = layout.contentHost
        fill.frame = layout.content
        content.frame = layout.content
        let outline = CGPath(roundedRect: shape, cornerWidth: radius, cornerHeight: radius, transform: nil)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        shadowLayer?.update(shape: outline, in: shape)
        if hasRim {
            rimLayer.frame = shape
            hairlineLayer.frame = layout.hairline
            hairlineLayer.cornerRadius = radius + 0.5
        }
        CATransaction.commit()
    }

    static func makeGlass(cornerRadius: CGFloat) -> NSView? {
        guard let cls = glassClass else { return nil }
        let glass = cls.init(frame: .zero)
        glass.setValue(0, forKey: "style")
        glass.setValue(cornerRadius, forKey: "cornerRadius")
        glass.wantsLayer = true
        return glass
    }

    public func animateAppearance(anchor: NSPoint, fromScale: CGFloat = LoomMenuPanel.appearScale) {
        guard let selfLayer = layer else { return }
        let duration = LoomMenuBubble.duration
        let restingRadius = selfLayer.cornerRadius
        let bubble = LoomMenuBubble(fromScale: fromScale, restingRadius: restingRadius, size: frame.size)
        let count = bubble.frames.count
        let morphsCorner = bubble.morphsCorner && backdrop != .glass
        var innerLayers: [CALayer] = []
        if effect is NSVisualEffectView, let l = effect?.layer { innerLayers.append(l) }
        if let l = fill.layer { innerLayers.append(l) }
        if let l = content.layer { innerLayers.append(l) }
        innerLayers.append(rimLayer)
        innerLayers.append(hairlineLayer)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        var keyTimes: [NSNumber] = []
        var transforms: [Any] = []
        var opacities: [Any] = []
        var radii: [Any] = []
        keyTimes.reserveCapacity(count)
        transforms.reserveCapacity(count)
        opacities.reserveCapacity(count)
        radii.reserveCapacity(count)
        let local = LoomMenuPlacement.appearanceOrigin(anchor: anchor, bounds: bounds, anchorPoint: selfLayer.anchorPoint, flipped: view.superview?.isFlipped ?? selfLayer.isGeometryFlipped)
        for frame in bubble.frames {
            var transform = CATransform3DIdentity
            transform = CATransform3DTranslate(transform, local.x, local.y, 0)
            transform = CATransform3DScale(transform, frame.scale, frame.scale, 1)
            transform = CATransform3DTranslate(transform, -local.x, -local.y, 0)
            keyTimes.append(NSNumber(value: frame.fraction))
            transforms.append(NSValue(caTransform3D: transform))
            opacities.append(NSNumber(value: Double(frame.opacity)))
            radii.append(NSNumber(value: Double(frame.radius)))
        }
        selfLayer.add(LoomMenuPanel.keyframe("transform", transforms, keyTimes, duration), forKey: "bubbleScale")
        selfLayer.add(LoomMenuPanel.keyframe("opacity", opacities, keyTimes, duration), forKey: "bubbleAlpha")
        if morphsCorner {
            let animation = LoomMenuPanel.keyframe("cornerRadius", radii, keyTimes, duration)
            let hairline = LoomMenuPanel.keyframe("cornerRadius", radii.map { NSNumber(value: (($0 as? NSNumber)?.doubleValue ?? 0) + 0.5) }, keyTimes, duration)
            for l in innerLayers + [selfLayer] {
                if l === hairlineLayer {
                    l.add(hairline, forKey: "bubbleCorner")
                } else {
                    l.cornerRadius = restingRadius
                    l.add(animation, forKey: "bubbleCorner")
                }
            }
        }
    }

    public func animateUnfold(anchor: NSPoint, duration: Double) {
        let shape = backdropRect ?? bounds
        let reveal = LoomMenuPanel.motion?.reveal ?? LoomMenuReveal(nil)
        let anchor = CGPoint(x: anchor.x, y: bounds.height - anchor.y)
        guard let selfLayer = layer, let plan = reveal.plan(anchor: anchor, shape: shape, duration: duration) else { return }
        let keyTimes = plan.fractions.map { NSNumber(value: $0) }
        let rects = plan.rects
        let opacities = plan.opacities.map { NSNumber(value: $0) }
        let views: [NSView] = [fill, content, effect is NSVisualEffectView ? effect : nil].compactMap { $0 }
        var targets: [(layer: CALayer, size: CGSize, local: (CGRect) -> CGRect)] = views.compactMap { view in
            view.layer.map { ($0, view.bounds.size, { rect in view.convert(rect, from: self.view) }) }
        }
        if hasRim {
            targets += [rimLayer, hairlineLayer].map { sublayer in
                let frame = sublayer.frame
                return (sublayer, frame.size, { rect in rect.offsetBy(dx: -frame.minX, dy: -frame.minY) })
            }
        }
        var masks: [(CALayer, CAShapeLayer)] = []
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        var veil: CAGradientLayer?
        if let fade = plan.fade, let color = fill.layer?.backgroundColor {
            let gradient = CAGradientLayer()
            gradient.frame = shape
            gradient.colors = [color.copy(alpha: 0) ?? color, color]
            let points = fade.starts.map { NSValue(point: $0) }
            let ends = fade.ends.map { NSValue(point: $0) }
            gradient.startPoint = fade.starts[fade.starts.count - 1]
            gradient.endPoint = fade.ends[fade.ends.count - 1]
            gradient.add(LoomMenuPanel.keyframe("startPoint", points, keyTimes, duration), forKey: "unfoldFade")
            gradient.add(LoomMenuPanel.keyframe("endPoint", ends, keyTimes, duration), forKey: "unfoldFadeEnd")
            selfLayer.addSublayer(gradient)
            targets.append((gradient, shape.size, { $0.offsetBy(dx: -shape.minX, dy: -shape.minY) }))
            veil = gradient
        }
        CATransaction.setCompletionBlock {
            veil?.removeFromSuperlayer()
            for (target, mask) in masks where target.mask === mask { target.mask = nil }
        }
        for (target, size, convert) in targets where target.mask == nil {
            let mask = CAShapeLayer()
            mask.frame = CGRect(origin: .zero, size: size)
            mask.fillColor = CGColor(gray: 0, alpha: 1)
            let paths = rects.map { rect -> CGPath in
                let local = convert(rect)
                let corner = LoomMenuPanelLayout.corner(radius, in: local)
                return CGPath(roundedRect: local, cornerWidth: corner, cornerHeight: corner, transform: nil)
            }
            mask.path = paths.last
            mask.add(LoomMenuPanel.keyframe("path", paths, keyTimes, duration), forKey: "unfold")
            target.mask = mask
            masks.append((target, mask))
        }
        selfLayer.add(LoomMenuPanel.keyframe("opacity", opacities, keyTimes, duration), forKey: "bubbleAlpha")
        if let shadowLayer {
            let local = rects.map { $0.offsetBy(dx: -shape.minX, dy: -shape.minY) }
            shadowLayer.animateOutline(local, radius: radius, times: keyTimes, duration: duration)
        }
        CATransaction.commit()
    }

    public static func unfold(_ fraction: Double, within share: Double) -> Double {
        LoomMenuReveal.unfold(fraction, within: share)
    }

    public func animateShow(anchor: NSPoint, fromScale: CGFloat = LoomMenuPanel.appearScale) {
        if let show = LoomMenuPanel.motion?.show {
            animateUnfold(anchor: anchor, duration: show)
        } else {
            animateAppearance(anchor: anchor, fromScale: fromScale)
        }
    }

    fileprivate static func keyframe(_ keyPath: String, _ values: [Any], _ keyTimes: [NSNumber], _ duration: Double) -> CAKeyframeAnimation {
        let animation = CAKeyframeAnimation(keyPath: keyPath)
        animation.values = values
        animation.keyTimes = keyTimes
        animation.duration = duration
        animation.calculationMode = .linear
        animation.isRemovedOnCompletion = true
        animation.fillMode = .forwards
        return animation
    }
}

public final class LoomMenuSurface {
    public static let inset = LoomMenuPlacement.inset
    public let panel: LoomMenuPanel
    let slot = LoomLayerSlot(interactive: true)

    public init(panel: LoomMenuPanel) {
        self.panel = panel
        slot.view.layer?.isOpaque = false
        slot.view.layer?.masksToBounds = false
        slot.view.autoresizesSubviews = false
        slot.view.addSubview(panel.view)
        slot.onResize = { [weak panel] size in
            panel?.frame = LoomMenuPlacement.panelFrame(in: size)
        }
        slot.passThroughBackground = true
    }

    public var frame: CGRect {
        get { slot.view.frame }
        set { slot.view.frame = newValue }
    }

    func dismiss(completion: @escaping () -> Void) {
        slot.ignoreHits = true
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = LoomMenuPanel.dismissDuration
            if let timing = LoomMenuPanel.dismissTiming { context.timingFunction = timing }
            slot.view.animator().alphaValue = 0
        }, completionHandler: {
            self.slot.view.removeFromSuperview()
            completion()
        })
    }
}

public enum LoomMenuLayout {
    public static let minWidth: CGFloat = 100
    public static let clickMaxHeight: CGFloat = 600
    public static let hoverMaxHeight: CGFloat = 288

    public static func naturalSize(_ view: LoomView) -> CGSize {
        view.updateNow()
        return view.layoutEngine.size(view.runtime.root, CGSize(width: CGFloat.infinity, height: CGFloat.infinity))
    }

    public static func measure(_ view: LoomView, maxHeight: CGFloat, screenHeight: CGFloat, entries: [LoomMenuEntry] = []) -> CGSize {
        let natural = naturalSize(view)
        let sizing = LoomMenuSizing(natural: natural, minWidth: minWidth, maxHeight: maxHeight, screenHeight: screenHeight, entries: entries)
        if let scrolls = view.runtime.value(of: "scrolls"), scrolls.isTruthy != sizing.scrolls {
            view.runtime.set("scrolls", .bool(sizing.scrolls))
        }
        let size = sizing.size
        view.frame = NSRect(origin: .zero, size: size)
        view.updateNow()
        return size
    }
}

private extension LoomMenuNavigation.ReturnKey {
    init(_ flags: NSEvent.ModifierFlags) {
        self.init(control: flags.contains(.control), option: flags.contains(.option),
                  shift: flags.contains(.shift), command: flags.contains(.command))
    }

    init?(_ event: NSEvent) {
        guard event.type == .keyDown, event.keyCode == 36 || event.keyCode == 76 else { return nil }
        self.init(event.modifierFlags)
    }
}

extension LoomMenuNavigation {
    public static func returnKeyEquivalent(key: String, modifiers: NSEvent.ModifierFlags) -> String? {
        ReturnKey(modifiers).label(for: key)
    }

    static func returnKeyEquivalent(_ entries: [LoomMenuEntry], for event: NSEvent) -> Int? {
        ReturnKey(event)?.match(in: entries)
    }

    public static func keyEquivalent(for event: NSEvent) -> String? {
        guard event.modifierFlags.intersection([.command, .shift, .option, .control]) == .command else { return nil }
        let fallback: String?
        switch event.keyCode {
        case 1: fallback = "⌘S"
        case 8: fallback = "⌘C"
        case 15: fallback = "⌘R"
        case 14: fallback = "⌘E"
        default: fallback = nil
        }
        return commandKey(characters: event.characters ?? "", fallback: fallback)
    }

    public static func typed(_ event: NSEvent) -> String {
        typed(event.characters ?? "")
    }
}

extension LoomMenuKeyPress {
    init(_ event: NSEvent) {
        self.init(key: LoomView.keyName(event), characters: event.characters ?? "", command: event.modifierFlags.contains(.command), isRepeat: event.isARepeat,
                  returnKey: LoomMenuNavigation.ReturnKey(event), shortcut: LoomMenuNavigation.keyEquivalent(for: event))
    }
}

final class LoomMenuWindow: NSPanel {
    private weak var previousMain: NSWindow?
    private var tookMain = false
    private weak var dismissalOwner: NSWindow?

    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { true }

    func show(asMain: Bool, currentMain: NSWindow?) {
        if asMain { previousMain = currentMain }
        orderFront(nil)
        if asMain {
            tookMain = true
            makeMain()
        }
    }

    func dismiss(over owner: NSWindow?, animated: Bool) {
        ignoresMouseEvents = true
        dismissalOwner = owner
        guard animated else {
            finishDismissal()
            return
        }
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = LoomMenuPanel.dismissDuration
            if let timing = LoomMenuPanel.dismissTiming { context.timingFunction = timing }
            animator().alphaValue = 0
        }, completionHandler: {
            self.finishDismissal()
        })
    }

    func finishDismissal(active: Bool = NSApp.isActive, currentMain: NSWindow? = NSApp.mainWindow, key: NSWindow? = NSApp.keyWindow) {
        let candidate: (NSWindow?) -> LoomMenuWindowDismissalPolicy.Candidate? = { window in
            window.map { .init(isSelf: $0 === self, isVisible: $0.isVisible, canBecomeMain: $0.canBecomeMain) }
        }
        switch LoomMenuWindowDismissalPolicy.restoration(
            tookMain: tookMain,
            appActive: active,
            currentMainIsSelf: currentMain === self,
            currentMainVisible: currentMain?.isVisible == true,
            previousMain: candidate(previousMain),
            keyWindow: candidate(key)
        ) {
        case .previousMain: previousMain?.makeMain()
        case .keyWindow: key?.makeMain()
        case .none: break
        }
        tookMain = false
        previousMain = nil
        dismissalOwner = nil
        orderOut(nil)
        contentView = nil
    }

    static func finishDismissals(over owner: NSWindow) {
        for case let window as LoomMenuWindow in NSApp.windows where window.dismissalOwner === owner {
            window.finishDismissal()
        }
    }
}

public final class LoomMenuPresenter {
    public enum AppearMode {
        case click
        case hover

        public var maxHeight: CGFloat {
            switch self {
            case .click: return LoomMenuLayout.clickMaxHeight
            case .hover: return LoomMenuLayout.hoverMaxHeight
            }
        }
    }

    public struct Style {
        public var backdrop: LoomMenuPanel.Backdrop
        public var dark, rim, consumeOutsideClick, keyboardSubmenus: Bool
        public var fill: CGColor
        public var cornerRadius: CGFloat
        public init(backdrop: LoomMenuPanel.Backdrop, dark: Bool, fill: CGColor, cornerRadius: CGFloat = LoomMenuPanel.cornerRadius, rim: Bool = true, consumeOutsideClick: Bool = false, keyboardSubmenus: Bool = false) {
            self.backdrop = backdrop
            self.dark = dark
            self.fill = fill
            self.cornerRadius = cornerRadius
            self.rim = rim
            self.consumeOutsideClick = consumeOutsideClick
            self.keyboardSubmenus = keyboardSubmenus
        }
    }

    final class Level {
        var entries: [LoomMenuEntry]
        let window: LoomMenuWindow
        let surface: LoomMenuSurface
        let content: LoomView
        let parentRow: Int?
        var source: AnyObject?
        var loading: LoomMenuSubtree.SubmenuLoad?
        var selected: Int?
        var hovered: Int?
        var submenuTimer: Timer?
        var hoverArmed: Int?
        var hoverTimer: Timer?

        init(entries: [LoomMenuEntry], window: LoomMenuWindow, surface: LoomMenuSurface, content: LoomView, parentRow: Int?) {
            self.entries = entries
            self.window = window
            self.surface = surface
            self.content = content
            self.parentRow = parentRow
        }

        var frame: NSRect {
            get { window.convertToScreen(surface.frame) }
            set { surface.frame = window.convertFromScreen(newValue) }
        }

        func contains(_ screenPoint: NSPoint) -> Bool {
            surface.panel.bounds.contains(surface.panel.view.convert(window.convertPoint(fromScreen: screenPoint), from: nil))
        }
    }

    public struct TopPanel {
        public let view: NSView
        public var size: NSSize
        public var extra: CGFloat
        public var alignsToOuterFrame = false
        public var appear: ((NSPoint) -> Void)?
        public var shown: ((CGFloat) -> Void)?

        public init(view: NSView, size: NSSize? = nil, extra: CGFloat = 0, appear: ((NSPoint) -> Void)? = nil, shown: ((CGFloat) -> Void)? = nil) {
            self.view = view
            self.size = size ?? view.frame.size
            self.extra = extra
            self.appear = appear
            self.shown = shown
        }
    }

    public static let topPanelOverlap = LoomMenuPlacement.topPanelOverlap
    public static let topPanelDrop = LoomMenuPlacement.topPanelDrop
    public static let submenuDelay: Double = 0.157
    public static let submenuCancelDelay: Double = 0.1
    public static let searchReset: Double = 0.3
    public static let hoverDelay: Double = 0.5

    public let style: Style
    public let appearMode: AppearMode
    public var name: String?
    public var maxHeight: CGFloat
    public var betterInside = false
    public var bottomAnchor = false
    public var anchorRect: NSRect?
    public var blocksParentInput = false
    public var usesWindowKeyboardRouting = false
    public var onPick: (([Int]) -> Void)?
    public var onHover: (([Int], LoomMenuEntry) -> Void)?
    public var onClose: (() -> Void)?
    public var onShow: (() -> Void)?
    public var onLevel: ((LoomView, AnyObject?) -> Void)?
    public var onLoadMore: ((AnyObject?) -> Void)?
    public var onEvent: ((String, [Value]) -> Bool)?
    public var shouldPick: (([Int], LoomMenuEntry) -> Bool)?
    public var rootSource: AnyObject?
    public var announceAccessibility: ((LoomView) -> Void)?
    public weak var morphOwner: NSView?
    public var topPanel: TopPanel?
    public var topPanelWindow: NSWindow? { topPanelHost == nil ? nil : host }
    public weak var sidePanelWindow: NSWindow?

    private let entries: [LoomMenuEntry]
    private let makeContent: (Value) -> LoomView
    private(set) var levels: [Level] = []
    private var host: LoomMenuWindow?
    private var topPanelHost: NSView?
    private weak var parentWindow: NSWindow?
    private weak var parentView: NSView?
    private var monitor: Any?
    private var openingPress: LoomOpeningPress?
    private var observers: [NSObjectProtocol] = []
    private var tick: Timer?
    private var interacted = false
    private var keyboardRevision = 0
    private var keyboard: LoomMenuKeyboard
    private var queryTimer: Timer?
    private var entriesRevision = 0
    private var hoverCloseTimer: Timer?
    private var restoreMouseMoved: Bool?
    public private(set) var isClosed = false
    public private(set) var pickedRow: (entry: LoomMenuEntry, content: LoomView, rect: NSRect)?

    private static var shown: [Weak] = []

    private struct Weak {
        weak var presenter: LoomMenuPresenter?
    }

    public init(entries: [LoomMenuEntry], style: Style, appearMode: AppearMode = .click, maxHeight: CGFloat? = nil, makeContent: @escaping (Value) -> LoomView) {
        self.entries = LoomMenuEntry.purify(entries)
        self.style = style
        self.keyboard = LoomMenuKeyboard(submenus: style.keyboardSubmenus)
        self.appearMode = appearMode
        self.maxHeight = maxHeight ?? appearMode.maxHeight
        self.makeContent = makeContent
    }

    deinit {
        teardown()
    }

    public static var isShown: Bool {
        isShown(excluding: [])
    }

    public static func isShown(excluding names: [String]) -> Bool {
        LoomMenuVisibilityPolicy.isShown(shown, excluding: names) { item in
            item.presenter.map { ($0.isClosed, $0.name) }
        }
    }

    public static func closeAll() {
        for item in shown { item.presenter?.close() }
        shown.removeAll { $0.presenter == nil || $0.presenter?.isClosed == true }
    }

    #if DEBUG
    public var liveDocument: AnyObject?

    public func reloadDocument(_ document: Document, context: LoomUIContext) {
        for (index, level) in levels.enumerated() {
            level.content.reload(context: context, document: document)
            guard let screen = level.window.screen ?? parentWindow?.screen else { continue }
            let size = LoomMenuLayout.measure(level.content, maxHeight: maxHeight, screenHeight: screen.visibleFrame.height, entries: level.entries)
            let frame = LoomMenuPlacement.resizedFrame(level.frame, content: size)
            level.frame = adjust(frame, parent: index == 0 ? nil : levels[index - 1])
            NSAccessibility.post(element: level.content, notification: .layoutChanged)
        }
        if let topPanel, let frame = levels.first?.frame {
            layoutTopPanel(topPanel, menu: frame)
        }
        fitHost()
    }
    #endif

    public var menuFrame: NSRect? { levels.first?.frame }

    public var windows: [NSWindow] { host.map { [$0] } ?? [] }

    private static var keepOpen = LoomMenuKeepOpenToken<LoomMenuPresenter>()

    public static func keepOpenOnNextMouseUp(for view: NSView? = nil) {
        keepOpen.arm(from: shown.compactMap(\.presenter)) { presenter in
            guard !presenter.isClosed else { return false }
            guard let view else { return true }
            return presenter.topPanel.map { view.isDescendant(of: $0.view) } ?? false
        }
    }

    private func consumeKeepOpen() -> Bool {
        LoomMenuPresenter.keepOpen.consume(for: self)
    }

    public static func topPanelFrame(menu rect: NSRect, size: NSSize, extra: CGFloat, alignsToOuterFrame: Bool = false) -> NSRect {
        LoomMenuPlacement.topPanelFrame(menu: rect, size: size, extra: extra, alignsToOuterFrame: alignsToOuterFrame)
    }

    public func show(event: NSEvent, from view: NSView) {
        LoomView.releaseActivePointerLock()
        guard !entries.isEmpty, let window = event.window ?? view.window, let screen = window.screen ?? NSScreen.main else { return }
        LoomMenuWindow.finishDismissals(over: window)
        if appearMode == .click, let press = LoomOpeningPress.current(in: window, event: event) {
            openingPress = press
            press.onRelease = { [weak self] point, dragged in
                self?.releaseOpeningPress(at: point, dragged: dragged)
            }
            press.protect()
        }
        LoomMenuPresenter.shown.removeAll { $0.presenter == nil || $0.presenter?.isClosed == true }
        LoomMenuPresenter.shown.append(Weak(presenter: self))
        parentWindow = window
        parentView = view
        if let morphOwner { LoomModalMorphContext.registerOwner(morphOwner) }
        let level = makeLevel(entries, screen: screen, parentRow: nil, source: rootSource)
        let size = level.surface.frame.size
        let trigger = window.convertPoint(toScreen: event.locationInWindow)
        let cursor: NSPoint
        switch event.type {
        case .leftMouseDown, .leftMouseUp, .rightMouseDown, .rightMouseUp, .otherMouseDown, .otherMouseUp:
            cursor = event.eventNumber == 0 ? trigger : NSEvent.mouseLocation
        default:
            cursor = trigger
        }
        let buttonFrame = appearMode == .hover ? view.superview.map { window.convertToScreen($0.convert(view.frame, to: nil)) } : nil
        let proposed = LoomMenuPlacement.rootFrame(trigger: trigger, button: buttonFrame, size: size,
                                                   bottomAnchor: bottomAnchor, rtl: LoomView.interfaceRightToLeft)
        let rect = adjust(proposed, parent: nil)
        levels.append(level)
        level.frame = rect
        fitHost()
        level.window.show(asMain: level.surface.panel.backdrop == .glass, currentMain: NSApp.mainWindow)
        let anchor = LoomMenuPlacement.anchor(rect: rect, cursor: cursor, button: anchorRect ?? buttonFrame)
        switch appearMode {
        case .click:
            level.surface.panel.animateShow(anchor: anchor)
        case .hover where LoomMenuPanel.motion?.show != nil:
            level.surface.panel.animateShow(anchor: anchor)
        case .hover:
            let fade = CABasicAnimation(keyPath: "opacity")
            fade.fromValue = 0.1
            fade.toValue = 1
            fade.duration = LoomMenuPanel.fadeDuration
            fade.timingFunction = CAMediaTimingFunction(name: .easeOut)
            level.surface.panel.layer?.add(fade, forKey: "opacity")
        }
        if let announceAccessibility {
            announceAccessibility(level.content)
        } else {
            NSAccessibility.post(element: level.content, notification: .layoutChanged)
        }
        if let topPanel { presentTopPanel(topPanel, menu: rect, over: level, cursor: cursor) }
        install()
        onShow?()
    }

    private func presentTopPanel(_ panel: TopPanel, menu rect: NSRect, over level: Level, cursor: NSPoint) {
        let frame = placedTopPanelFrame(menu: rect, panel: panel)
        let window = level.window
        let container = NSView(frame: window.convertFromScreen(frame))
        container.wantsLayer = true
        container.layer?.isOpaque = false
        let viewSize = panel.view.frame.size
        panel.view.removeFromSuperview()
        panel.view.frame = LoomMenuPlacement.topPanelContentFrame(in: frame, content: viewSize, extra: panel.extra)
        container.addSubview(panel.view)
        window.contentView?.addSubview(container, positioned: .below, relativeTo: level.surface.slot.view)
        topPanelHost = container
        fitHost()
        panel.shown?(level.surface.panel.bounds.height)
        if let appear = panel.appear {
            appear(panel.view.convert(window.convertPoint(fromScreen: cursor), from: nil))
        } else if let layer = container.layer {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            let fade = CABasicAnimation(keyPath: "opacity")
            fade.fromValue = 0.1
            fade.toValue = 1
            fade.duration = LoomMenuPanel.fadeDuration
            fade.timingFunction = CAMediaTimingFunction(name: .easeOut)
            layer.add(fade, forKey: "opacity")
            let spring = CASpringAnimation(keyPath: "transform")
            spring.mass = 5
            spring.stiffness = 900
            spring.damping = 88
            spring.duration = spring.settlingDuration
            spring.timingFunction = CAMediaTimingFunction(name: .linear)
            spring.speed = Float(spring.duration / 0.28)
            let rawAnchor = LoomMenuPlacement.topPanelAnchor(menu: rect, frame: frame, cursor: cursor)
            let anchor = LoomMenuPlacement.appearanceOrigin(anchor: rawAnchor, bounds: container.bounds, anchorPoint: layer.anchorPoint, flipped: container.superview?.isFlipped ?? false)
            func scaled(_ scale: CGFloat) -> NSValue {
                var t = CATransform3DTranslate(CATransform3DIdentity, anchor.x, anchor.y, 0)
                t = CATransform3DScale(t, scale, scale, 1)
                return NSValue(caTransform3D: CATransform3DTranslate(t, -anchor.x, -anchor.y, 0))
            }
            spring.fromValue = scaled(0.2)
            spring.toValue = scaled(1)
            spring.isRemovedOnCompletion = true
            spring.fillMode = .forwards
            layer.add(spring, forKey: "transform")
            CATransaction.commit()
        }
    }

    private func layoutTopPanel(_ panel: TopPanel, menu: NSRect) {
        guard let host, let topPanelHost else { return }
        topPanelHost.frame = host.convertFromScreen(placedTopPanelFrame(menu: menu, panel: panel))
    }

    private func fitHost() {
        guard let host, let content = host.contentView else { return }
        let views = content.subviews.map { (view: $0, frame: host.convertToScreen($0.frame)) }
        guard let frame = LoomMenuPlacement.hostFrame(containing: views.map { $0.frame }) else { return }
        guard host.frame != frame else { return }
        host.setFrame(frame, display: false)
        for (view, rect) in views {
            view.frame = host.convertFromScreen(rect)
        }
    }

    private func makeHost() -> LoomMenuWindow {
        let window = LoomMenuWindow(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.level = .popUpMenu
        window.backgroundColor = .clear
        window.isOpaque = false
        window.hasShadow = false
        window.becomesKeyOnlyIfNeeded = true
        window.hidesOnDeactivate = false
        window.animationBehavior = .none
        window.colorSpace = parentWindow?.colorSpace ?? .sRGB
        window.appearance = NSAppearance.loom(dark: style.dark)
        let content = NSView(frame: .zero)
        content.autoresizesSubviews = false
        content.wantsLayer = true
        content.layer?.isOpaque = false
        window.contentView = content
        host = window
        return window
    }

    private func makeLevel(_ entries: [LoomMenuEntry], screen: NSScreen, parentRow: Int?, source: AnyObject?) -> Level {
        let content = makeContent(.list(entries.map { $0.data }))
        content.backgroundToken = "clear"
        content.setAccessibilityRole(.menu)
        let size = LoomMenuLayout.measure(content, maxHeight: maxHeight, screenHeight: screen.visibleFrame.height, entries: entries)
        let panel = LoomMenuPanel(content: content, backdrop: style.backdrop, dark: style.dark, fill: style.fill, scale: screen.backingScaleFactor, cornerRadius: style.cornerRadius, rim: style.rim, shadow: style.backdrop == .glass && LoomMenuPanel.supportsGlass ? .glassMenu : .menu)
        let surface = LoomMenuSurface(panel: panel)
        surface.frame = CGRect(origin: .zero, size: LoomMenuPlacement.surfaceSize(content: size))
        let window = host ?? makeHost()
        window.contentView?.addSubview(surface.slot.view)
        let level = Level(entries: entries, window: window, surface: surface, content: content, parentRow: parentRow)
        level.source = source
        panel.moved = { [weak self, weak level] event in
            guard let self, let level, self.levels.last(where: { $0.contains(NSEvent.mouseLocation) }) === level else { return }
            level.content.mouseMoved(with: event)
            self.pointerMoved(in: level, event: event)
        }
        panel.exited = { [weak self, weak level] event in
            guard let self, let level else { return }
            level.content.mouseExited(with: event)
            self.pointerExited(level)
        }
        panel.view.addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: panel.view, userInfo: nil))
        content.onEmit = { [weak self, weak level] name, args in
            guard let self, let level else { return }
            if name == "menuLoadMore" {
                self.onLoadMore?(level.source)
                return
            }
            if name != "menuPick" {
                if self.onEvent?(name, args) == true { self.closeAll() }
                return
            }
            guard let index = args.first?.asInt else { return }
            self.activate(level, row: index, byMouse: true)
        }
        onLevel?(content, source)
        return level
    }

    public func update(source: AnyObject, entries: [LoomMenuEntry]) {
        guard !isClosed else { return }
        let entries = LoomMenuEntry.purify(entries)
        for (index, level) in levels.enumerated() where level.source === source {
            let plan = LoomMenuSubtree.update(entries: entries, previous: level.entries, index: index,
                childRow: levels.dropFirst(index + 1).first?.parentRow, selected: level.selected, hovered: level.hovered)
            if let start = plan.dismissFrom {
                dismiss(from: start)
                if start == index { return }
            }
            entriesRevision &+= 1
            for affected in levels.dropFirst(index) where affected.hoverTimer != nil { arm(affected, nil) }
            level.entries = entries
            if plan.clearSelection { select(level, nil) }
            if plan.clearHover { hover(level, nil) }
            level.content.runtime.set("items", .list(entries.map { $0.data }))
            resize(level, at: index)
            if let row = plan.gainedSelected, level.selected == row {
                presentSubmenu(from: level, row: row)
            } else if let row = plan.gainedHovered, level.submenuTimer == nil {
                level.submenuTimer = Timer.scheduledTimer(withTimeInterval: LoomMenuPresenter.submenuDelay, repeats: false) { [weak self, weak level] _ in
                    guard let self, let level, !self.isClosed, self.row(in: level, at: NSEvent.mouseLocation) == row else { return }
                    self.presentSubmenu(from: level, row: row)
                }
            }
        }
    }

    @discardableResult
    public func updateSubmenu(source: AnyObject, entries: [LoomMenuEntry]) -> Bool {
        guard !isClosed else { return false }
        let entries = LoomMenuEntry.purify(entries)
        guard !entries.isEmpty else { return false }
        var found = false
        for level in levels where LoomMenuSubtree.replaceSubmenu(&level.entries, source: source, with: entries) {
            found = true
        }
        return found
    }

    private func resize(_ level: Level, at index: Int) {
        guard let screen = level.window.screen ?? parentWindow?.screen else { return }
        let size = LoomMenuLayout.measure(level.content, maxHeight: maxHeight, screenHeight: screen.visibleFrame.height, entries: level.entries)
        let old = level.frame
        var frame = LoomMenuPlacement.resizedFrame(old, content: size)
        frame = index == 0 ? keepInside(frame) : adjust(frame, parent: levels[index - 1])
        guard frame != old else { return }
        level.frame = frame
        if index == 0, let topPanel, topPanelHost != nil {
            layoutTopPanel(topPanel, menu: frame)
        }
        fitHost()
        if index == 0 { topPanel?.shown?(level.surface.panel.bounds.height) }
    }

    private var visibleBounds: NSRect? {
        guard let owner = parentWindow, let screen = owner.screen else { return nil }
        return LoomMenuVisibilityPolicy.visibleBounds(betterInside: betterInside, isFullScreen: owner.styleMask.contains(.fullScreen),
                                                      ownerFrame: owner.frame, screenVisibleFrame: screen.visibleFrame)
    }

    private func keepInside(_ rect: NSRect) -> NSRect {
        guard let visible = visibleBounds else { return rect }
        return LoomMenuPlacement.constrained(rect, to: visible, topPanel: false)
    }

    private func placedTopPanelFrame(menu rect: NSRect, panel: TopPanel) -> NSRect {
        let frame = LoomMenuPresenter.topPanelFrame(menu: rect, size: panel.size, extra: panel.extra, alignsToOuterFrame: panel.alignsToOuterFrame)
        guard let visible = visibleBounds else { return frame }
        return LoomMenuPlacement.constrained(frame, to: visible, topPanel: true)
    }

    private func install() {
        guard monitor == nil else { return }
        if let parentWindow, !parentWindow.acceptsMouseMovedEvents {
            restoreMouseMoved = false
            parentWindow.acceptsMouseMovedEvents = true
        }
        var eventMask: NSEvent.EventTypeMask = [.keyDown, .leftMouseDown, .leftMouseUp, .rightMouseDown, .rightMouseUp, .otherMouseDown, .mouseMoved, .scrollWheel]
        if blocksParentInput {
            eventMask.formUnion([.mouseEntered, .mouseExited])
        }
        monitor = NSEvent.addLocalMonitorForEvents(matching: eventMask) { [weak self] event in
            guard let self, !self.isClosed else { return event }
            return self.handle(event)
        }
        let center = NotificationCenter.default
        if let parentWindow {
            let parentOrigin = parentWindow.frame.origin
            observers.append(center.addObserver(forName: NSWindow.didMoveNotification, object: parentWindow, queue: .main) { [weak self, weak parentWindow] _ in
                guard let parentWindow, parentWindow.frame.origin != parentOrigin else { return }
                self?.closeAll()
            })
            observers.append(center.addObserver(forName: NSWindow.didResignKeyNotification, object: parentWindow, queue: .main) { [weak self] _ in
                guard let self else { return }
                if NSApp.keyWindow == nil || !self.windows.contains(where: { $0 === NSApp.keyWindow }) { self.closeAll() }
            })
            observers.append(center.addObserver(forName: NSWindow.willCloseNotification, object: parentWindow, queue: .main) { [weak self] _ in self?.close() })
        }
        observers.append(center.addObserver(forName: NSApplication.didResignActiveNotification, object: nil, queue: .main) { [weak self] _ in self?.closeAll() })
        let tick = Timer(timeInterval: 0.05, repeats: true) { [weak self] _ in
            guard let self else { return }
            if self.parentView?.window == nil { self.close() }
        }
        RunLoop.main.add(tick, forMode: .common)
        self.tick = tick
    }

    private func routePointerEvent(_ event: NSEvent) -> NSEvent? {
        guard let host, event.window === host, let content = host.contentView else { return event }
        switch event.type {
        case .leftMouseDown, .leftMouseUp, .rightMouseDown, .rightMouseUp, .otherMouseDown, .scrollWheel, .mouseMoved:
            if let hit = content.hitTest(event.locationInWindow), hit !== content, hit !== topPanelHost { return event }
        default:
            return event
        }
        let point = host.convertPoint(toScreen: event.locationInWindow)
        let number = NSWindow.windowNumber(at: point, belowWindowWithWindowNumber: host.windowNumber)
        guard let window = NSApp.window(withWindowNumber: number) else { return nil }
        let wheel = event.type == .scrollWheel
        let moved = wheel || event.type == .mouseMoved
        let mouse = NSEvent.mouseEvent(with: wheel ? .mouseMoved : event.type, location: window.convertPoint(fromScreen: point),
            modifierFlags: event.modifierFlags, timestamp: event.timestamp, windowNumber: number, context: nil,
            eventNumber: moved ? 0 : event.eventNumber, clickCount: moved ? 0 : event.clickCount, pressure: moved ? 0 : event.pressure)
        guard wheel else { return mouse }
        guard let source = event.cgEvent, let target = mouse?.cgEvent else { return nil }
        target.type = .scrollWheel
        for field: CGEventField in [.scrollWheelEventDeltaAxis1, .scrollWheelEventDeltaAxis2, .scrollWheelEventDeltaAxis3,
                                    .scrollWheelEventPointDeltaAxis1, .scrollWheelEventPointDeltaAxis2, .scrollWheelEventPointDeltaAxis3,
                                    .scrollWheelEventIsContinuous, .scrollWheelEventScrollPhase, .scrollWheelEventMomentumPhase, .scrollWheelEventScrollCount] {
            target.setIntegerValueField(field, value: source.getIntegerValueField(field))
        }
        for field: CGEventField in [.scrollWheelEventFixedPtDeltaAxis1, .scrollWheelEventFixedPtDeltaAxis2, .scrollWheelEventFixedPtDeltaAxis3] {
            target.setDoubleValueField(field, value: source.getDoubleValueField(field))
        }
        return NSEvent(cgEvent: target)
    }

    private func isTopPanelEvent(_ event: NSEvent) -> Bool {
        guard let host, let panelView = topPanel?.view, event.window === host else { return false }
        return host.contentView?.hitTest(event.locationInWindow)?.isDescendant(of: panelView) ?? false
    }

    func handle(_ event: NSEvent) -> NSEvent? {
        if openingPress?.consume(event) == true { return nil }
        let routedEvent = routePointerEvent(event)
        let eventWindow = routedEvent?.window
        let inMenu = eventWindow != nil && eventWindow === host
        let isSidePanel = sidePanelWindow != nil && eventWindow === sidePanelWindow
        let isParentEvent = parentWindow != nil && eventWindow === parentWindow
        let expandedWindow = topPanelWindow != nil ? topPanel?.view.window : nil
        let hasExpandedTopPanel = expandedWindow != nil && expandedWindow !== topPanelWindow
        let kind = LoomMenuEventPolicy.EventKind(routedEvent ?? event)
        let context = LoomMenuEventPolicy.Context(
            appearMode: appearMode == .click ? .click : .hover,
            consumeOutsideClick: style.consumeOutsideClick,
            blocksParentInput: blocksParentInput,
            usesWindowKeyboardRouting: usesWindowKeyboardRouting,
            inMenu: inMenu,
            isSidePanel: isSidePanel,
            isParentEvent: isParentEvent,
            hasRoutedEvent: routedEvent != nil,
            hasExpandedTopPanel: hasExpandedTopPanel,
            inExpandedTopPanel: hasExpandedTopPanel && eventWindow === expandedWindow,
            isTopPanel: kind == .leftMouseUp && routedEvent.map(isTopPanelEvent) == true
        )
        switch LoomMenuEventPolicy.route(kind, context: context, interacted: &interacted, consumeKeepOpen: consumeKeepOpen) {
        case .passThrough:
            return routedEvent
        case .swallow:
            return nil
        case let .handleKeyDown(swallowIfUnhandled):
            return handleKeyDown(event) || swallowIfUnhandled ? nil : event
        case .consumeOutsideDrag:
            let button = event.buttonNumber
            var release: Any?
            release = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown, .leftMouseUp, .rightMouseUp, .otherMouseUp, .leftMouseDragged, .rightMouseDragged, .otherMouseDragged]) { next in
                let decision = LoomMenuEventPolicy.outsideClickMonitor(
                    sameButton: next.buttonNumber == button,
                    isDrag: [.leftMouseDragged, .rightMouseDragged, .otherMouseDragged].contains(next.type),
                    isUp: [.leftMouseUp, .rightMouseUp, .otherMouseUp].contains(next.type)
                )
                if decision.removesMonitor {
                    if let release { NSEvent.removeMonitor(release) }
                    release = nil
                }
                return decision.swallows ? nil : next
            }
            closeAll()
            return nil
        case let .closeAll(swallow):
            closeAll()
            return swallow ? nil : routedEvent
        case .closeAllAsync:
            DispatchQueue.main.async { [weak self] in self?.closeAll() }
            return routedEvent
        case let .closeUnanimated(swallow):
            close(animated: false)
            return swallow ? nil : routedEvent
        case let .checkHover(swallow):
            checkHover()
            return swallow ? nil : routedEvent
        }
    }

    private var active: Level? { levels.last }

    private func releaseOpeningPress(at point: NSPoint, dragged: Bool) {
        openingPress = nil
        guard !isClosed else { return }
        interacted = true
        guard dragged, let level = levels.reversed().first(where: {
            $0.content.bounds.contains($0.content.convert($0.window.convertPoint(fromScreen: point), from: nil))
        }), let row = row(in: level, at: point) else { return }
        activate(level, row: row, byMouse: true)
    }

    @discardableResult
    public func handleKeyDown(_ event: NSEvent) -> Bool {
        guard let level = active else { return false }
        if style.keyboardSubmenus {
            keyboardRevision &+= 1
            for open in levels {
                open.submenuTimer?.invalidate()
                arm(open, nil)
            }
        }
        switch keyboard.press(LoomMenuKeyPress(event), entries: level.entries, selected: level.selected, hovered: level.hovered,
                              parentRow: levels.count > 1 ? level.parentRow : nil, rtl: LoomView.interfaceRightToLeft) {
        case .pass:
            return false
        case .consume:
            break
        case .close:
            closeAll()
        case let .back(row):
            dismiss(from: levels.count - 1)
            if let parent = active, parent.entries.indices.contains(row) { select(parent, row) }
        case let .activate(row):
            select(level, row)
            activate(level, row: row, byMouse: false)
        case let .shortcut(key):
            invokeKeyEquivalent(key)
        case let .search(row):
            queryTimer?.invalidate()
            queryTimer = Timer.scheduledTimer(withTimeInterval: LoomMenuPresenter.searchReset, repeats: false) { [weak self] _ in self?.keyboard.endSearch() }
            if let row { select(level, row) }
        case let .select(row):
            select(level, row)
        }
        return true
    }

    public func invokeKeyEquivalent(_ key: String) {
        guard let level = active, let row = LoomMenuNavigation.keyEquivalent(level.entries, key: key) else { return }
        let revision = entriesRevision
        select(level, row)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.02) { [weak self, weak level] in
            guard let self, let level, self.active === level, self.entriesRevision == revision else { return }
            self.activate(level, row: row, byMouse: false)
        }
    }

    func select(_ level: Level, _ row: Int?) {
        guard level.selected != row else { return }
        level.selected = row
        level.content.runtime.set("selected", .int(row ?? -1))
        if let row { level.content.reveal(id: "menu.\(row)", animated: true, flash: false) }
    }

    func activate(_ level: Level, row: Int, byMouse: Bool) {
        guard !isClosed, row >= 0, row < level.entries.count else { return }
        let entry = level.entries[row]
        switch LoomMenuSubtree.activation(entry, byMouse: byMouse) {
        case .ignore: return
        case let .submenu(focus):
            presentSubmenu(from: level, row: row, focus: focus)
            return
        case .pick: break
        }
        let path = self.path(level, row: row)
        if let shouldPick, !shouldPick(path, entry) { return }
        arm(level, nil)
        registerMorphSnapshot(level, row: row)
        pickedRow = (entry, level.content, level.content.element(id: "menu.\(row)").map { level.content.rect(of: $0) } ?? .zero)
        onPick?(path)
        pickedRow = nil
        closeAll()
    }

    private func path(_ level: Level, row: Int) -> [Int] {
        guard let index = levels.firstIndex(where: { $0 === level }) else { return [row] }
        return LoomMenuSubtree.path(levels: levels[...index].lazy.map(\.parentRow), row: row)
    }

    func arm(_ level: Level, _ row: Int?) {
        guard let action = LoomMenuSubtree.arm(row, current: level.hoverArmed, entries: level.entries, handlesHover: onHover != nil) else { return }
        level.hoverArmed = row
        level.hoverTimer?.invalidate()
        level.hoverTimer = nil
        guard case let .schedule(row) = action else { return }
        level.hoverTimer = Timer.scheduledTimer(withTimeInterval: LoomMenuPresenter.hoverDelay, repeats: false) { [weak self, weak level] _ in
            guard let self, let level, !self.isClosed, level.hoverArmed == row, self.levels.contains(where: { $0 === level }) else { return }
            level.hoverTimer = nil
            self.onHover?(self.path(level, row: row), level.entries[row])
        }
    }

    private func registerMorphSnapshot(_ level: Level, row: Int) {
        guard let element = level.content.element(id: "menu.\(row)") else { return }
        let rect = level.content.rect(of: element)
        guard rect.width >= 1, rect.height >= 1, let image = LoomModalMorph.controlImage(level.content, rect: rect) else { return }
        LoomModalMorphContext.register(image: image, screenRect: level.window.convertToScreen(level.content.convert(rect, to: nil)))
    }

    static func pointerRows(in content: LoomView, entries: [LoomMenuEntry], at point: CGPoint, includingHighlight: Bool) -> (hovered: Int?, highlighted: Int?) {
        var elements: [String: Element] = [:]
        func collect(_ element: Element) {
            let id = element.style.id
            if id.hasPrefix("menu."), elements[id] == nil { elements[id] = element }
            for child in element.children where element.hostsChosenAlternative(child) {
                collect(child)
            }
        }
        collect(content.runtime.root)

        return LoomMenuSubtree.pointerRows(rects: { index in
            elements["menu.\(index)"].map { content.rect(of: $0) }
        }, entries: entries, at: point, includingHighlight: includingHighlight)
    }

    private func pointerRows(in level: Level, at screenPoint: NSPoint, includingHighlight: Bool) -> (hovered: Int?, highlighted: Int?) {
        let point = level.content.convert(level.window.convertPoint(fromScreen: screenPoint), from: nil)
        return Self.pointerRows(in: level.content, entries: level.entries, at: point, includingHighlight: includingHighlight)
    }

    private func row(in level: Level, at screenPoint: NSPoint) -> Int? {
        pointerRows(in: level, at: screenPoint, includingHighlight: false).hovered
    }

    private func pointerMoved(in level: Level, event: NSEvent) {
        hoverCloseTimer?.invalidate()
        hoverCloseTimer = nil
        let mouse = NSEvent.mouseLocation
        guard let index = levels.firstIndex(where: { $0 === level }) else { return }
        let child = levels.dropFirst(index + 1).first
        let move = LoomMenuSubtree.pointerMove(over: pointerRows(in: level, at: mouse, includingHighlight: true), entries: level.entries,
                                               selected: level.selected, childRow: child?.parentRow)
        hover(level, move.highlighted)
        arm(level, move.highlighted)
        if move.clearsSelection { select(level, nil) }
        if move.leavesSubmenu, let child { scheduleCancel(child) }
        level.submenuTimer?.invalidate()
        level.submenuTimer = nil
        guard let hovered = move.opening else { return }
        level.submenuTimer = Timer.scheduledTimer(withTimeInterval: LoomMenuPresenter.submenuDelay, repeats: false) { [weak self, weak level] _ in
            guard let self, let level, !self.isClosed, self.row(in: level, at: NSEvent.mouseLocation) == hovered else { return }
            self.presentSubmenu(from: level, row: hovered)
        }
    }

    func hover(_ level: Level, _ row: Int?) {
        guard level.hovered != row else { return }
        level.hovered = row
        level.content.runtime.set("hovered", .int(row ?? -1))
    }

    private func pointerExited(_ level: Level) {
        hover(level, nil)
        arm(level, nil)
        level.submenuTimer?.invalidate()
        level.submenuTimer = nil
        if appearMode == .hover { checkHover() }
    }

    private func scheduleCancel(_ child: Level) {
        let revision = keyboardRevision
        DispatchQueue.main.asyncAfter(deadline: .now() + LoomMenuPresenter.submenuCancelDelay) { [weak self, weak child] in
            guard let self, self.keyboardRevision == revision, let child, let at = self.levels.firstIndex(where: { $0 === child }), at > 0 else { return }
            let mouse = NSEvent.mouseLocation
            if child.contains(mouse) { return }
            if let parentRow = child.parentRow, self.row(in: self.levels[at - 1], at: mouse) == parentRow { return }
            self.dismiss(from: at)
        }
    }

    private func dismiss(from index: Int) {
        guard let clearSelection = LoomMenuSubtree.dismiss(from: index, count: levels.count,
            parentSelection: levels[index - 1].selected, parentRow: levels[index].parentRow) else { return }
        let removed = levels[index...]
        levels.removeSubrange(index...)
        if clearSelection, let parent = levels.last { select(parent, nil) }
        for level in removed {
            release(level)
            level.surface.dismiss { [weak self] in self?.fitHost() }
        }
    }

    private func release(_ level: Level) {
        level.submenuTimer?.invalidate()
        level.hoverTimer?.invalidate()
        level.hoverTimer = nil
        level.content.onEmit = nil
    }

    private func presentSubmenu(from level: Level, row: Int, focus: LoomMenuSubtree.SubmenuFocus) {
        presentSubmenu(from: level, row: row)
        if focus == .keyboard, let child = levels.last, child.parentRow == row {
            select(child, LoomMenuNavigation.step(child.entries, from: nil, forward: true, wrap: style.keyboardSubmenus))
        }
    }

    func presentSubmenu(from level: Level, row: Int) {
        guard !isClosed, let index = levels.firstIndex(where: { $0 === level }) else { return }
        if index + 1 < levels.count {
            if levels[index + 1].parentRow == row { return }
            dismiss(from: index + 1)
        }
        guard let screen = level.window.screen ?? NSScreen.main, let element = level.content.element(id: "menu.\(row)") else { return }
        let entry = level.entries[row]
        if entry.submenu.isEmpty {
            guard let load = entry.loadSubmenu, level.loading?.row != row else { return }
            let pending = LoomMenuSubtree.SubmenuLoad(row: row, entry: entry, keyboardRevision: keyboardRevision)
            level.loading = pending
            load { [weak self, weak level] entries in
                guard let self, let level, !self.isClosed, self.levels.contains(where: { $0 === level }),
                      pending.accept(entries, in: level.entries, loading: &level.loading) else { return }
                level.entries[row].submenu = entries
                level.entries[row].loadSubmenu = nil
                guard let focus = pending.focus(keyboardRevision: self.keyboardRevision,
                                                hovered: self.row(in: level, at: NSEvent.mouseLocation), selected: level.selected) else { return }
                self.presentSubmenu(from: level, row: row, focus: focus)
            }
            return
        }
        let child = makeLevel(entry.submenu, screen: screen, parentRow: row, source: entry.source)
        select(level, row)
        let itemRect = level.content.rect(of: element)
        let itemWindow = level.content.convert(itemRect, to: nil)
        let itemScreen = level.window.convertToScreen(itemWindow)
        let itemSize = CGSize(width: itemRect.width, height: itemRect.height)
        let proposed = LoomMenuPlacement.submenuFrame(item: itemScreen, itemSize: itemSize,
                                                      size: child.surface.frame.size, rtl: LoomView.interfaceRightToLeft)
        let rect = adjust(proposed, parent: level)
        levels.append(child)
        child.frame = rect
        fitHost()
        let anchor = LoomMenuPlacement.submenuAnchor(rect: rect, item: itemScreen, panel: child.surface.panel.frame)
        child.surface.panel.animateShow(anchor: anchor, fromScale: LoomMenuPanel.submenuAppearScale)
        NSAccessibility.post(element: child.content, notification: .layoutChanged)
    }

    private func adjust(_ rect: NSRect, parent: Level?) -> NSRect {
        guard let owner = parentWindow, let screen = owner.screen else { return rect }
        let fullScreen = owner.styleMask.contains(.fullScreen)
        let visible = (parent != nil || !betterInside) && !fullScreen ? screen.visibleFrame : owner.frame
        return LoomMenuPlacement.adjusted(rect, visible: visible, fullScreen: fullScreen, parent: parent?.frame, rtl: LoomView.interfaceRightToLeft)
    }

    private func checkHover() {
        guard appearMode == .hover, let view = parentView, let window = view.window, let superview = view.superview else { return }
        let frame = window.convertToScreen(superview.convert(view.frame, to: nil))
        let mouse = NSEvent.mouseLocation
        let inside = frame.contains(mouse) || levels.contains { $0.contains(mouse) }
        if inside {
            hoverCloseTimer?.invalidate()
            hoverCloseTimer = nil
        } else if hoverCloseTimer == nil {
            hoverCloseTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: false) { [weak self] _ in self?.closeAll() }
        }
    }

    public func closeAll() {
        LoomMenuPresenter.closeAll()
        close()
    }

    public func close() {
        close(animated: true)
    }

    private func close(animated: Bool) {
        guard !isClosed else { return }
        isClosed = true
        let closing = levels
        levels.removeAll()
        teardown()
        for level in closing { release(level) }
        host?.dismiss(over: parentWindow, animated: animated)
        host = nil
        topPanelHost = nil
        onClose?()
        if let owner = morphOwner {
            DispatchQueue.main.async { [weak owner] in
                if let owner { LoomModalMorphContext.clearOwner(owner) }
            }
        }
    }

    private func teardown() {
        openingPress = nil
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        for observer in observers { NotificationCenter.default.removeObserver(observer) }
        observers.removeAll()
        tick?.invalidate()
        tick = nil
        queryTimer?.invalidate()
        queryTimer = nil
        hoverCloseTimer?.invalidate()
        hoverCloseTimer = nil
        if restoreMouseMoved == false { parentWindow?.acceptsMouseMovedEvents = false }
        restoreMouseMoved = nil
    }
}

private extension LoomMenuEventPolicy.EventKind {
    init(_ event: NSEvent) {
        switch event.type {
        case .keyDown: self = .keyDown(event.keyCode)
        case .leftMouseDown: self = .leftMouseDown
        case .rightMouseDown: self = .rightMouseDown
        case .otherMouseDown: self = .otherMouseDown
        case .leftMouseUp: self = .leftMouseUp
        case .rightMouseUp: self = .rightMouseUp
        case .mouseMoved: self = .mouseMoved
        case .mouseEntered: self = .mouseEntered
        case .mouseExited: self = .mouseExited
        case .scrollWheel: self = .scrollWheel
        default: self = .other
        }
    }
}

public protocol ContextMenuSource: AnyObject {
    var presentationPalette: AnyObject { get }
    var items: [ContextMenuItem] { get set }
    var parentItem: ContextMenuItem? { get }
    func refresh()
}

open class ContextMenuItem: NSObject {
    public static var disposeContextObject: ((Any) -> Void)?

    public enum State { case on, off }

    public private(set) var entry: LoomMenuEntry
    public var title: String {
        get { entry.title }
        set { entry.title = newValue; redraw() }
    }
    public var isEnabled: Bool {
        get { entry.enabled }
        set { entry.enabled = newValue; redraw() }
    }
    public var isSeparatorItem: Bool { entry.separator }
    public static func separator() -> ContextMenuItem {
        let item = ContextMenuItem("")
        item.entry.separator = true
        item.entry.data = .record(["separator": .bool(true)])
        return item
    }
    public var isHidden = false { didSet { redraw() } }
    public var image: LoomImage? { didSet { redraw() } }
    public var state: State { didSet { redraw() } }
    public var keyEquivalent = "" { didSet { redraw() } }
    public var keyEquivalentModifierMask: NSEvent.ModifierFlags = .command { didSet { redraw() } }
    public var childMenu: ContextMenuSource?

    public weak var owningMenu: ContextMenuSource? {
        didSet { if owningMenu !== oldValue, owningMenu != nil { didAttachToMenu() } }
    }

    open func didAttachToMenu() {}

    open override func isEqual(_ object: Any?) -> Bool {
        guard let item = object as? ContextMenuItem else { return false }
        return LoomMenuVisibilityPolicy.equal(item.title, item.state, to: title, state)
    }

    public typealias KeyEquiavalent = LoomContextMenuKeyEquivalent

    open var rowFields: [String: Any] { [:] }

    open func rowEvent(_ name: String, value: Any?) -> Bool { false }

    public var handler: (() -> Void)?
    public var hover: (() -> Void)?
    public var contextObject: Any?

    public var customImage: LoomViewSlot?
    public var itemImage: String? { didSet { redraw() } }
    public var templateImage: LoomImage? { didSet { redraw() } }

    public var destructive: Bool { didSet { redraw() } }

    public func redraw() { owningMenu?.refresh() }

    public var stateOnImage: LoomImage? { didSet { redraw() } }

    public var lockImage: LoomImage? { didSet { redraw() } }

    public let keyEquivalentValue: KeyEquiavalent
    public let titleSpans: Value?
    public let overrideWidth: CGFloat?
    public let removeTail: Bool
    public let locked: Bool

    public init(_ title: String, handler: (() -> Void)? = nil, hover: (() -> Void)? = nil, image: LoomImage? = nil, state: State? = nil, destructive: Bool = false, itemImage: String? = nil, keyEquivalent: KeyEquiavalent = .none, removeTail: Bool = true, overrideWidth: CGFloat? = nil, titleSpans: Value? = nil, locked: Bool = false) {
        self.handler = handler
        self.hover = hover
        self.destructive = destructive
        self.itemImage = itemImage
        self.removeTail = removeTail
        self.overrideWidth = overrideWidth
        self.keyEquivalentValue = keyEquivalent
        self.titleSpans = titleSpans
        self.locked = locked
        let truncated = LoomMenuVisibilityPolicy.title(title, removeTail: removeTail)
        self.entry = LoomMenuEntry(title: truncated)
        self.image = image
        self.state = state ?? .off
        super.init()
    }

    deinit {
        if let contextObject { Self.disposeContextObject?(contextObject) }
    }
}

public struct LoomTextMenu {
    public let event: NSEvent
    public let text: String
    public let link: String?
    public let attributedText: NSAttributedString?
    public let linkValue: Any?
    public let linkText: String?
    public let selectionRange: NSRange?
    public let selectionOnly: Bool
    public let spans: LoomRichText?

    public init(event: NSEvent, text: String, link: String?, attributedText: NSAttributedString? = nil, linkValue: Any? = nil, linkText: String? = nil, selectionRange: NSRange? = nil, selectionOnly: Bool = false, spans: LoomRichText? = nil) {
        self.event = event
        self.text = text
        self.link = link
        self.attributedText = attributedText
        self.linkValue = linkValue ?? link
        self.linkText = linkText ?? link
        self.selectionRange = selectionRange
        self.selectionOnly = selectionOnly
        self.spans = spans
    }
}

extension LoomView {
    @discardableResult
    func openContextMenu(_ event: NSEvent, at p: CGPoint) -> Bool {
        if let hit = textActionHit(at: p) {
            if let element = hit.element, hasTextSelection(in: element), let box = textBox(element),
               box.selectionRects(textSelection.range).contains(where: { $0.standardized.contains(textPoint(element, box, root: p)) }),
               openTextMenu(element, event: event, at: p) { return true }
            menuEvent = event
            defer { menuEvent = nil }
            return performTextAction("menu", hit)
        }
        guard let e = contextMenuElement(at: p) else { return false }
        if opensMenu(e) { return openMenu(e, event: event) }
        if openTextMenu(e, event: event, at: p) { return true }
        guard let target = menuTarget(e) else { return false }
        return openMenu(target, event: event)
    }

    func openTextMenu(_ e: Element, event: NSEvent, at p: CGPoint) -> Bool {
        guard let present = textMenu, let content = textMenuContent(e, at: p) else { return false }
        let selection = content.selection
        menuEvent = event
        defer { menuEvent = nil }
        present(self, LoomTextMenu(event: event, text: selection.text, link: content.link, attributedText: content.attributed, linkValue: content.linkValue, linkText: selection.linkText,
                                   selectionRange: selection.range, selectionOnly: content.selectionOnly, spans: content.spans))
        return true
    }
}
