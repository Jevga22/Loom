import AppKit
import LoomCore

public final class LoomWindowOverlay {
    public let view: LoomView
    public private(set) weak var presenter: LoomView?
    public private(set) var isClosed = false

    init(view: LoomView, presenter: LoomView) {
        self.view = view
        self.presenter = presenter
        view.hostHitTest = { _, _ in nil }
        view.backgroundToken = "clear"
        view.acceptsFocus = false
    }

    func attach() -> Bool {
        guard let presenter, let content = presenter.window?.contentView else { return false }
        view.theme = presenter.theme
        view.frame = content.bounds
        view.autoresizingMask = [.width, .height]
        content.addSubview(view, positioned: .above, relativeTo: nil)
        view.updateNow()
        return true
    }

    public func rect(ofElement id: String, in source: LoomView) -> CGRect? {
        guard let element = source.element(id: id) else { return nil }
        return view.convert(source.rect(of: element), from: source)
    }

    @discardableResult
    public func handOff(elementId: String, to presenter: LoomView, elementId target: String) -> Bool {
        guard let control = view.releaseNativeControl(id: elementId) else { return false }
        return presenter.adoptNative(control, forElementId: target)
    }

    public func syncTheme() {
        if let presenter { view.theme = presenter.theme }
    }

    public func close() {
        guard !isClosed else { return }
        isClosed = true
        view.removeFromSuperview()
        presenter?.windowOverlays.removeAll { $0 === self }
    }
}

extension LoomView {
    @discardableResult
    public func presentWindowOverlay(_ document: Document, initialState: [String: Value] = [:], images: LoomImageSource? = nil,
                                     media: LoomNativeControlFactory? = nil, layers: LoomHostedLayerFactory? = nil,
                                     trust overlayTrust: LoomTrust? = nil) -> LoomWindowOverlay? {
        guard window != nil else { return nil }
        let view = LoomView(document: document, theme: theme, initialState: initialState, images: images, media: media, layers: layers,
                            trust: min(overlayTrust ?? trust, trust))
        let overlay = LoomWindowOverlay(view: view, presenter: self)
        guard overlay.attach() else { return nil }
        windowOverlays.append(overlay)
        return overlay
    }

    func closeWindowOverlays() {
        let overlays = windowOverlays
        windowOverlays.removeAll()
        for overlay in overlays { overlay.close() }
    }
}

private final class LoomOverlayHostWindow: NSWindow {
    var takesKey = false
    override var canBecomeKey: Bool { takesKey }
}

public final class LoomOverlayWindow {
    public let window: NSWindow
    public let view: LoomView
    private var borrowed = BorrowedViews<NSView, NSWindow>()

    public static func spanning(_ rects: [CGRect]) -> CGRect { OverlayFrame.span(rects).integral }

    public static var reducesMotion: () -> Bool = { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    public static func commonScreen(_ rects: [CGRect], screens: [CGRect]? = nil) -> CGRect? {
        OverlayFrame.screen(holding: rects, of: screens ?? NSScreen.screens.map(\.frame))
    }

    public static func screenFrame(spanning rects: [CGRect], margin: CGFloat = 0, screens: [CGRect]? = nil) -> CGRect? {
        OverlayFrame.onScreen(spanning: rects, margin: margin, screens: screens ?? NSScreen.screens.map(\.frame))
    }

    public static func beforeNextWait(_ body: @escaping () -> Void) {
        var pending: (() -> Void)? = body
        let observer = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue | CFRunLoopActivity.exit.rawValue, false, 1_999_999) { _, _ in
            autoreleasepool {
                let run = pending
                pending = nil
                run?()
            }
        }
        CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
    }

    public init(document: Document, screenFrame: CGRect, level: NSWindow.Level = .normal, theme: LoomTheme = .light,
                initialState: [String: Value] = [:], images: LoomImageSource? = nil, media: LoomNativeControlFactory? = nil,
                layers: LoomHostedLayerFactory? = nil, trust: LoomTrust = .user) {
        window = LoomOverlayHostWindow(contentRect: screenFrame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.isOpaque = false
        window.backgroundColor = .clear
        window.hasShadow = false
        window.ignoresMouseEvents = true
        window.level = level
        window.collectionBehavior = [.transient, .ignoresCycle, .fullScreenAuxiliary]
        view = LoomView(document: document, theme: theme, initialState: initialState, frame: CGRect(origin: .zero, size: screenFrame.size),
                        images: images, media: media, layers: layers, trust: trust)
        view.hostHitTest = { _, _ in nil }
        view.backgroundToken = "clear"
        view.acceptsFocus = false
        view.autoresizingMask = [.width, .height]
        window.contentView = view
    }

    public func show(above target: NSWindow?, takesKey: Bool = false) {
        window.disableScreenUpdatesUntilFlush()
        if let target {
            window.level = target.level
            window.order(.above, relativeTo: target.windowNumber)
        } else {
            window.orderFrontRegardless()
        }
        if takesKey {
            (window as? LoomOverlayHostWindow)?.takesKey = true
            window.makeKey()
        }
        view.updateNow()
    }

    public func rect(fromScreen rect: CGRect) -> CGRect {
        view.convert(window.convertFromScreen(rect), from: nil)
    }

    public func rect(ofElement id: String) -> CGRect? {
        view.element(id: id).map { view.rect(of: $0) }
    }

    public func borrow(_ hosted: NSView, at frame: CGRect) {
        if !borrowed.contains(hosted) {
            let contentWindow = hosted.window.flatMap { $0.contentView === hosted ? $0 : nil }
            borrowed.borrow(hosted, frame: hosted.frame, home: hosted.superview, siblings: hosted.superview?.subviews ?? [], window: contentWindow)
            if let contentWindow {
                let placeholder = NSView(frame: hosted.frame)
                placeholder.autoresizingMask = hosted.autoresizingMask
                contentWindow.contentView = placeholder
            }
        }
        if hosted.superview !== view { view.addSubview(hosted, positioned: .above, relativeTo: nil) }
        hosted.frame = frame
    }

    public func borrow(_ hosted: NSView, into id: String, completion: (() -> Void)? = nil) {
        view.updateNow()
        borrow(hosted, at: rect(ofElement: id) ?? hosted.frame)
        view.mirrorKeyframes(of: id, onto: hosted, holdsLastFrame: true, completion: completion)
    }

    public func mirror(_ id: String, onto foreign: NSView, completion: (() -> Void)? = nil) {
        view.mirrorKeyframes(of: id, onto: foreign, completion: completion)
    }

    public func mirror(_ id: String, onto layer: CALayer, completion: (() -> Void)? = nil) {
        view.mirrorKeyframes(of: id, onto: layer, completion: completion)
    }

    public func giveBack(_ hosted: NSView, to target: NSWindow) {
        target.disableScreenUpdatesUntilFlush()
        release(hosted)
        target.contentView = hosted
    }

    public func release(_ hosted: NSView) {
        view.stopMirroringKeyframes(onto: hosted)
        if borrowed.release(hosted) { hosted.removeFromSuperview() }
    }

    public func giveBack(_ hosted: NSView) {
        view.stopMirroringKeyframes(onto: hosted)
        guard let (place, frame) = borrowed.giveBack(hosted, siblings: \.subviews) else { return }
        switch place {
        case let .content(window):
            window.disableScreenUpdatesUntilFlush()
            hosted.removeFromSuperview()
            window.contentView = hosted
            return
        case .nowhere:
            hosted.removeFromSuperview()
            return
        case let .above(sibling, home): home.addSubview(hosted, positioned: .above, relativeTo: sibling)
        case let .bottom(home): home.addSubview(hosted, positioned: .below, relativeTo: nil)
        }
        hosted.frame = frame
    }

    public func finish() {
        for hosted in borrowed.lastFirst { giveBack(hosted) }
        view.forgetKeyframeMirrors()
        window.orderOut(nil)
        window.contentView = nil
    }

    public func close() {
        for hosted in borrowed.lastFirst { giveBack(hosted) }
        for mirror in view.keyframeMirrors {
            if let target = mirror.target { view.stopMirroringKeyframes(onto: target) }
        }
        window.orderOut(nil)
        window.contentView = nil
    }
}

extension LoomSnapshotImages {
    public static func capture(_ view: NSView, maximumPointSize: CGFloat? = nil, scale requestedScale: CGFloat? = nil) -> CGImage? {
        let size = view.bounds.size
        guard let scale = captureScale(of: size, maximumPointSize: maximumPointSize, requested: requestedScale, window: view.window?.loomRasterScale) else { return nil }
        if let layer = view.layer {
            return LoomRaster.capture(size: size, scale: scale, flipped: layer.contentsAreFlipped() || view.isFlipped) { layer.render(in: $0) }
        }
        guard let pixels = LoomRuntimeLimits.bitmap(width: size.width, height: size.height, scale: scale),
              let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { return nil }
        view.cacheDisplay(in: view.bounds, to: rep)
        guard let image = rep.cgImage else { return nil }
        let frame = CGRect(x: 0, y: 0, width: pixels.width, height: pixels.height)
        return LoomRaster.image(in: frame, scale: 1, flipped: false, space: LoomRasterSpace.sRGB) { $0.draw(image, in: frame) }
    }
}

public enum LoomWindowPop {
    public static let scale = WindowPopScale.away
    static let key = "loom.windowPop"
    private static var pops = WindowPops<NSWindow>()

    public static func show(_ window: NSWindow, content: NSView?, fade: Double = 0.2, scaleDuration: Double = 0.3) {
        pops.show(window)
        window.alphaValue = 0
        window.makeKeyAndOrderFront(nil)
        window.orderFrontRegardless()
        if let content { scaleCenter(content, hiding: false, duration: scaleDuration) }
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = fade
            window.animator().alphaValue = 1
        }, completionHandler: nil)
    }

    public static func hide(_ window: NSWindow, content: NSView?, duration: Double = 0.3, completion: (() -> Void)? = nil) {
        if let content { scaleCenter(content, hiding: true, duration: duration) }
        let hide = pops.hide(window)
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = duration
            window.animator().alphaValue = 0
        }, completionHandler: {
            if pops.finish(hide, of: window) {
                window.orderOut(nil)
                window.alphaValue = 1
                content?.layer?.removeAnimation(forKey: key)
            }
            completion?()
        })
    }

    public static func fadeInTitlebar(of window: NSWindow, duration: Double = 0.2) {
        let buttons = [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton].compactMap { window.standardWindowButton($0) }
        var views: [NSView] = buttons
        if window.titleVisibility == .visible, !window.title.isEmpty, let titlebar = buttons.first?.superview {
            views += titlebar.subviews.filter { $0 is NSTextField }
        }
        let alphas = views.map { ($0, $0.alphaValue) }
        alphas.forEach { $0.0.alphaValue = 0 }
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = duration
            alphas.forEach { $0.0.animator().alphaValue = $0.1 }
        }, completionHandler: nil)
    }

    private static func scaleCenter(_ content: NSView, hiding: Bool, duration: Double) {
        guard let pop = WindowPopScale(hiding: hiding, reducesMotion: LoomOverlayWindow.reducesMotion(), size: content.frame.size, scale: content.window?.loomRasterScale) else { return }
        if content.layer == nil { content.wantsLayer = true }
        guard let layer = content.layer else { return }
        let animation = CABasicAnimation(keyPath: "transform")
        animation.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
        animation.fromValue = NSValue(caTransform3D: CATransform3D(pop.from))
        animation.toValue = NSValue(caTransform3D: CATransform3D(pop.to))
        animation.duration = duration
        animation.fillMode = .forwards
        animation.isRemovedOnCompletion = !pop.holds
        layer.add(animation, forKey: key)
    }
}

public protocol LoomOverlayEffect: AnyObject {
    var layer: CALayer { get }
    func play(finished: @escaping () -> Void)
}

public typealias LoomOverlayEffectFactory = (_ name: String, _ size: CGSize) -> LoomOverlayEffect?

final class LoomOverlayLayer: CALayer {
    override func action(forKey event: String) -> CAAction? { NSNull() }
}

final class LoomOverlayEffects {
    private let container = LoomOverlayLayer()
    private var running: [ObjectIdentifier: (effect: LoomOverlayEffect, layer: CALayer, finish: () -> Void)] = [:]

    init(over host: CALayer) {
        container.anchorPoint = .zero
        container.zPosition = 10_000
        container.masksToBounds = false
        host.addSublayer(container)
    }

    var count: Int { running.count }

    func add(_ effect: LoomOverlayEffect, _ plan: OverlayEffectPlan, in bounds: CGRect, finish: @escaping () -> Void) -> ObjectIdentifier {
        container.frame = bounds
        let layer = effect.layer, key = ObjectIdentifier(layer)
        running[key] = (effect, layer, finish)
        guard let flight = plan.flight else {
            layer.frame = plan.frame
            container.addSublayer(layer)
            return key
        }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer.frame = plan.frame
        container.addSublayer(layer)
        LoomParabola.animate(layer, from: flight.from, to: flight.to, duration: plan.duration, elevation: flight.elevation, peak: flight.scale,
                             begin: container.convertTime(CACurrentMediaTime(), from: nil), removeOnCompletion: false)
        CATransaction.commit()
        return key
    }

    func remove(_ key: ObjectIdentifier) {
        guard let entry = running.removeValue(forKey: key) else { return }
        entry.layer.removeAllAnimations()
        entry.layer.removeFromSuperlayer()
        entry.finish()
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
