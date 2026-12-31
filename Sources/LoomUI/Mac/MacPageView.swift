import AppKit
import CLoomBridge
import CLoomMacDisplay
import LoomApp
import LoomBridge
import LoomCore
import LoomCoreAnimationCA
import LoomNavigation

package final class LoomMacPageView: NSView, LoomRuntimeDelegate, LoomFlightPage {
    private weak var page: Page?
    let session: LoomRustSession
    package var windowAttachment: UInt64 = 0, windowOverlays: [LoomWindowOverlay] = []
    package var onUpdate: ((LoomMetrics) -> Void)?, onWindowChange: ((LoomWindowChange) -> Void)?
    package var onFrameSizeChange: ((CGSize, CGSize) -> Void)?
    package var onHostHide: (() -> Void)?, onHostUnhide: (() -> Void)?
    package var shouldScroll: ((LoomPlatformEvent) -> Bool)?
    package var acceptsFocus: Bool
    package var structuralAnimation = 0.0 { didSet { if opened { session.setStructuralAnimation(structuralAnimation) } } }
    private var opened = false, presenting = false, asked = false
    package override var needsLayout: Bool {
        get { super.needsLayout }
        set { super.needsLayout = newValue; if newValue, presenting { asked = true } }
    }
    private var held: (work: DispatchWorkItem, point: CGPoint)?
    private var base: LoomTheme, tokens: LoomDocumentTokenState
    package var makeRevealIcon: LoomRevealIconFactory?
    package var allowsRevealDirection: ((CGFloat) -> Bool)?
    package var onRevealChange: ((String?) -> Void)?
    private var rowIcons: [String: (holder: CALayer, icon: LoomRevealIcon)] = [:]
    private var rowIconSerial = 0
    private var reveal: (flags: UInt8, id: String)?
    package var isRevealActive: Bool { (reveal?.flags ?? 0) & 2 != 0 }
    package var isRevealOpen: Bool { (reveal?.flags ?? 0) & 4 != 0 }
    package var isTrackingReveal: Bool { (reveal?.flags ?? 0) & 8 != 0 }
    private let text: TextSystem
    private let content = CALayer()
    let display: LoomMacDisplay
    private var landed: [LoomPresentationHost] = [], routesFlights = false
    private(set) var pins: LoomRowPins?
    let renderer: LoomPageLayers
    private var imageSource: LoomImageSource?
    private let deliveredImages: LoomImageSource?
    private var mediaFactory: LoomNativeControlFactory?
    private var layerFactory: LoomHostedLayerFactory?
    package var trust: LoomTrust { session.trust }
    package var runtime: LoomRustSession { session }
    package var loomIsVisible: Bool { showsFrames(ignoringOcclusion: LoomFrameClock.assumeVisible) }
    private var shaderGeneration = 0
    private var shaders: [UInt64: LoomLayer] = [:]
    private var finishShaders: () -> Void = {}
    package var sounds: LoomAudioAssetSource? {
        didSet {
            guard sounds !== oldValue else { return }
            session.stepFollower?.willStep()
            if page?.closed == false { needsLayout = true }
        }
    }
    private var slots = LoomPageSlots(), artworks: [UInt64: Element] = [:], stillSlots = Set<UInt64>()
    private var placed: [UInt64: (stamp: LoomHostedStamp, style: Style?, place: CGRect, frame: CGRect, clips: [ObjectIdentifier])] = [:]
    private var slotTracks: [ObjectIdentifier: LoomSlotPlay] = [:]
    private let followedOpacity = LoomFollowedOpacity()
    private var planes: [CALayer] { [display.lowerRoot, content, display.upperRoot, display.liftRoot].compactMap { $0 } }
    private var makeHostField: LoomNativeControlFactory?
    private var focusWatch: NSKeyValueObservation?
    private var tracking: [NSTrackingArea] = [], hovers = false
    private var reducedMotion = false
    private var composition: LoomApp.Value?

    init(page: Page, document: Document, context: LoomUIContext, values: [String: LoomApp.Value], frame: CGRect, images: LoomImageSource?,
         media: LoomNativeControlFactory? = nil, mediaMeasure: LoomNativeControlMeasure? = nil, layers: LoomHostedLayerFactory? = nil, source: LoomImageSource? = nil, trust: LoomTrust = .app) {
        self.page = page
        (imageSource, deliveredImages) = (source, images)
        layerFactory = layers
        mediaFactory = document.has(.media) ? media ?? context.makeNativeControl : nil
        acceptsFocus = document.meta["acceptsFocus"]?.isTruthy ?? true
        backgroundToken = document.meta["background"]?.asString ?? "background"
        (base, tokens) = (context.theme, LoomDocumentTokenState(document: document, initialState: values))
        let theme = base.applyingDocumentTokens(document.meta, state: tokens.value)
        let environment = ContextEnvironment(context)
        text = TextSystem(theme: theme)
        text.images = source
        text.measureMedia = mediaMeasure
        text.measureNativeControl = context.measureNativeControl
        environment.textSystem = text
        session = LoomRustSession(document: document, environment: environment, initialState: values,
                                  lazy: context.virtualizesLists, libraries: context.libraries, trust: trust,
                                  maximumElements: context.maximumElements,
                                  spanTextLayout: environment, text: text, pageRules: context.pageRules, mode: .direct)
        display = LoomMacDisplay(root: content, enabled: true)
        renderer = LoomPageLayers(theme: theme, root: content)
        renderer.textSystem = text
        renderer.scale = text.scale
        renderer.trust = trust
        renderer.images = source
        renderer.hostedLayers = layers
        renderer.glassFactory = context.makeGlass
        renderer.glassGroupFactory = context.makeGlassGroup
        display.providesTextFields = context.makeNativeControl != nil && context.nativeControls.contains(.textField)
        if display.providesTextFields && document.uses(.rich) { makeHostField = context.makeNativeControl }
        super.init(frame: frame)
        if document.hasRowPins { pins = LoomRowPins(view: self) }
        wantsLayer = true
        layerContentsRedrawPolicy = .never
        for plane in planes {
            plane.prepareLoomContent()
            layer?.addSublayer(plane)
        }
        display.upperRoot.zPosition = 1
        display.raisesInScrolls = document.meta["aboveNativesInScrolls"]?.isTruthy == true
        session.delegate = self
        renderer.hostView = self
        renderer.loadShaders(of: document) { [weak self] in
            self?.shaderGeneration &+= 1
            self?.needsLayout = true
        }
        finishShaders = display.bindShaders(passthrough: true)
        display.afterPresent = { [weak self] in
            if let self, !slots.mounts.isEmpty {
                if updateSlots().map({ !$0 || self.mountSlots() }) != true { needsLayout = true }
                pins.map(placePinnedSlots)
            }
            self?.thumbLenses.drop(all: false)
            self?.finishPresentedShaders()
            self?.reportScroll()
        }
        display.shaderLayer = { [weak self] identifier, instance, frame, list in
            guard let self, let page = session.handle else { return nil }
            var unused: UInt8 = 0
            guard let bytes = try? loom_page_element_into(page.id, instance, &unused, 0).bytes() else { return nil }
            var reader = LoomRustReader(bytes)
            guard reader.byte() == 255, let spec = reader.value(), let (passes, instances) = reader.shaderParts(), reader.isAtEnd else { return nil }
            let layer = shaders[identifier] ?? LoomLayer()
            layer.bounds.size = frame.size
            layer.contentsScale = text.scale
            renderer.bindShader(layer, .rect, spec, passes: passes, instances: instances, list: list)
            layer.shader?.inputs?.refresh()
            if layer.shader?.fill == true { layer.shader?.refresh() }
            shaders[identifier] = layer
            return layer
        }
        display.glassPress = LoomPageLayers.pressPane
        thumbLenses.show(on: display)
        if document.uses(.scene3d) {
            display.sceneModel = LoomPlugins.sceneModel
            display.sceneChanged = { [weak self] in self?.resourcesChanged() }
        }
        session.onPageRetired = { [weak self, weak page] in
            self?.display.frameView = nil
            self?.pinRows(to: nil)
            self?.dropReveal()
            self?.releaseFlights()
            self?.releaseSlots()
            self?.releaseShaders()
            page?.close()
        }
        display.maskImage = { [weak self] name, use in
            if let image = self?.text.theme.images?(name) { use(image) }
        }
        display.wallpaperImage = { [weak self] name, _, _, use in
            guard let theme = self?.text.theme else { return nil }
            if name.isEmpty, case let .pattern(image, _, _, _, _)? = theme.wallpaper { use(image) }
            else if let image = theme.images?(name) { use(image) }
            return nil
        }
        display.resourceLayer = { [weak self] resource, identity, instance, name, frame, paint, textFlags in
            guard let self else { return nil }
            if !rowIcons.isEmpty, let button = rowIcons[name] { return button.holder }
            if resource == .text || paint || resource == .glass || resource == .glassGroup || resource == .control {
                var unused: UInt8 = 0
                guard let page = session.handle, let bytes = try? loom_page_element_into(page.id, instance, &unused, 0).bytes() else { return nil }
                var reader = LoomRustReader(bytes)
                if resource == .control {
                    guard bytes.first == NodeKind.particles.rawValue, let tail = reader.splitTail(), let element = reader.hostedLeaf(size: frame.size) else { return nil }
                    let layer = LoomLayer()
                    layer.bounds.size = frame.size
                    renderer.applyEmitter(layer, element, LoomHostedEmitter.read(tail)?.emitter)
                    return layer
                }
                if resource == .glass || resource == .glassGroup {
                    guard let rows = reader.rows() else { return nil }
                    let pane = renderer.pageSurface(rows, frame, group: resource == .glassGroup, scale: text.scale)
                    pane?.surface?.page = renderer
                    return pane
                }
                if paint {
                    var style = Style()
                    guard let leaf = reader.readLeaf(into: &style) else { return nil }
                    if resource == .text, let spec = style.textPath {
                        let box = text.box(style, font: leaf.font, foreground: leaf.foreground, maxWidth: frame.width)
                        let color = text.theme.color(leaf.foreground, default: "text")
                        let space = LoomRasterSpace.of(window), scale = text.scale
                        let animate = !reducedMotion && !TextLayer.reducesMotion()
                        let align = style.textAlign, fallbackAlign = style.pageTextFlow.align
                        return LoomMacPaintGrown(scale, .center, false) { layer, kept in
                            let bounds = CGRect(origin: .zero, size: frame.size)
                            guard bounds.width > 0, bounds.height > 0 else {
                                (kept as? TextPathLetters)?.remove()
                                layer.contents = nil
                                return nil
                            }
                            var current = kept as? TextPathLetters
                            var carried: CGFloat = 0
                            if let old = current, !old.matches(box, color, frame.size, scale) || !old.builtFor(spec) || old.moves != animate {
                                carried = old.travelled(spec, on: layer) ?? 0
                                old.remove()
                                current = nil
                            }
                            if current == nil {
                                guard let made = TextPathLetters(box: box, spec: spec, color: color, bounds: bounds, scale: scale, inset: Insets(), align: align, space: space) else {
                                    layer.contents = TextRasterizer.raster(box, color: color, size: frame.size, scale: scale, inset: Insets(), align: fallbackAlign, space: space, direct: true)
                                    return box
                                }
                                current = made
                            }
                            guard let letters = current else { return nil }
                            layer.contents = nil
                            if letters.container.superlayer !== layer { layer.addSublayer(letters.container) }
                            letters.place(spec, bounds: bounds, animate: animate, carried: carried)
                            return letters
                        }
                    }
                    return LoomRustPage.directLeaf(text, renderer, resource, style, leaf.font, leaf.foreground, frame.size,
                                                   textFlags, slides: loom_page_text_slides(page.id, instance), always: true)
                }
                return nil
            }
            if resource == .media, let element = slots.mounts[identity]?.element ?? artwork(identity, instance, name, frame.size) {
                let previous = element.renderObject as? LoomHostedLayer
                if let hosted = previous ?? (name.hasPrefix("frames:") ? LoomFramesLayer() : layerFactory?(element)) {
                    if previous == nil {
                        element.renderObject = hosted
                        hosted.mount(in: self)
                    }
                    LoomHostedLayersPlan.syncLayer(hosted, element: element, bounds: CGRect(origin: .zero, size: frame.size),
                        previousSize: previous?.layer.bounds.size, scale: text.scale, space: LoomRasterSpace.of(window), theme: text.theme)
                    return hosted.layer
                }
            }
            let layer = CALayer()
            if resource == .media, self.media != nil { return layer }
            layer.contentsScale = text.scale
            layer.actions = ["contents": NSNull()]
            if resource == .picture, name.hasPrefix(LoomFlights.ghostPrefix) {
                layer.contents = LoomFlights.ghost(named: name)
                return layer
            }
            var style = Style(), leaf: (kind: NodeKind, font: FontSpec, foreground: ColorRef?)?
            if resource == .picture, !name.isEmpty, let page = session.handle {
                var unused: UInt8 = 0
                guard let bytes = try? loom_page_element_into(page.id, instance, &unused, 0).bytes() else { return layer }
                var reader = LoomRustReader(bytes)
                leaf = reader.readLeaf(into: &style)
                if leaf == nil { return layer }
            }
            let picture = style.leafImage, tint = ImageLayer.ownTint(style, theme: text.theme)
            if leaf != nil, ImageLayer.clips(picture.mode) { layer.masksToBounds = true }
            if let images = images ?? imageSource, images.handles(name) {
                let transforms = imageSource?.appliesTransforms(name) == true
                if leaf != nil, !transforms { layer.contentsGravity = ImageLayer.ordinaryGravity(picture.mode) }
                let request = images.loadImage(name, size: frame.size, scale: text.scale, options: LoomImageOptions(contentMode: picture.mode.isEmpty ? "fill" : picture.mode)) { [weak self, weak layer] image, animated in
                    guard let layer else { return }
                    let shade = picture.linearGray && tint == nil ? image.map(LoomLinearGray.image) : image
                    layer.contents = tint.flatMap { tint in shade.flatMap { ImageLayer.tinted($0, tint, grey: picture.greyTint) } } ?? shade
                    if animated, image != nil, self?.reducedMotion == false {
                        let fade = CABasicAnimation(keyPath: "contents")
                        fade.duration = LoomSourceImageState<CGImage>.arrivalFade
                        layer.add(fade, forKey: "contents")
                    }
                }
                layer.setValue(request, forKey: "loomMediaRequest")
            } else if let leaf {
                let fallback = LoomSymbolStyle.fallback(picture.symbol, name: name)
                layer.contentsGravity = ImageLayer.gravity(picture.mode)
                let resolved = ImageLayer.resolvePlain(style, font: leaf.font, foreground: leaf.foreground, name: fallback ?? name,
                    symbolFallback: fallback, size: frame.size, scale: text.scale, theme: text.theme, space: nil, tint: tint)
                layer.contentsCenter = resolved?.center ?? ImageLayer.fullCenter
                layer.contents = resolved?.image
            } else {
                layer.contents = text.theme.images?(name)
            }
            return layer
        }
        if session.dropTargets { registerForDraggedTypes(LoomDropContents.types) }
    }

    package required init?(coder: NSCoder) { nil }
    deinit { display.frameView = nil; releaseSlots(); releaseShaders() }

    package override var isFlipped: Bool { true }
    package override func makeBackingLayer() -> CALayer { LoomRootLayer() }
    package var allowsHitTest: ((CGPoint) -> Bool)?, claimsHitBeforeSubviews: ((CGPoint) -> Bool)?, claimsUnhandledHit: ((CGPoint) -> Bool)?
    package var hitTestRegions: [CGRect]?, passesThroughNonInteractive = false, passesThroughUnpainted = false
    package override func hitTest(_ point: CGPoint) -> LoomPlatformView? { hostHitTest.map { $0(point) { routedHit(point) } } ?? routedHit(point) }
    private func artwork(_ identity: UInt64, _ instance: UInt32, _ name: String, _ size: CGSize) -> Element? {
        guard layerFactory != nil, name.hasPrefix("layer:"), let page = session.handle else { return nil }
        var unused: UInt8 = 0
        guard let bytes = try? loom_page_element_into(page.id, instance, &unused, 0).bytes() else { return nil }
        var reader = LoomRustReader(bytes)
        guard let element = reader.hostedLeaf(size: size) else { return nil }
        if let old = artworks.updateValue(element, forKey: identity) {
            if old.style.image == element.style.image { element.renderObject = old.renderObject } else { releaseSlot(old) }
        }
        return element
    }
    private func routedHit(_ point: CGPoint) -> LoomPlatformView? {
        routeHit(at: convert(point, from: superview), overflowing: { nil }, native: {
            let p = convert(point, from: superview)
            guard let hit = super.hitTest(point), hit !== self else { return super.hitTest(point) }
            let outer = superview, mounted = slots.mounts.compactMap { id, mount in (mount.element.renderObject as? LoomNativeControl).map { ($0, mount.element, placed[id]?.clips ?? []) } }
            let found = LoomNativeHitWalk(root: self, rootHit: self, owner: self, parent: { $0.superview }, children: { $0.subviews },
                                          passes: { view, isItself in
                                              guard let (control, element, clips) = mounted.first(where: { $0.0.view === view }) else { return nil }
                                              return control.hitPolicy.passes(isHitItself: isItself, isClipped: LoomHitClip.cuts(p, off: element, owners: clips) { $0.frame })
                                          },
                                          hit: { $0.hitTest($1.convert(point, from: outer)) }, raisedHit: { _ in nil }).resolve(hit)
            guard let found, found !== self, !mounted.contains(where: { $0.0.view.layer?.zPosition != 0 && found.isDescendant(of: $0.0.view) }) else { return found }
            return session.handle?.observe([.string("foreground"), .double(p.x), .double(p.y)])?.firstFlag == true ? self : found
        })
    }
    package override var acceptsFirstResponder: Bool { acceptsFocus || isEditable }
    package var firstMouse: ((LoomPlatformEvent?) -> Bool)?
    package override func acceptsFirstMouse(for event: NSEvent?) -> Bool { firstMouse?(event) ?? true }
    package var loomCallOrigin: AnyObject { self }
    package func loomRuntime(_ runtime: LoomRustSession, emitted name: String, args: [LoomApp.Value]) { page?.emit(name, args) }
    package func loomRuntimeNeedsFlush(_ runtime: LoomRustSession) {
        needsLayout = true
        if window == nil { DispatchQueue.main.async { [weak self] in self?.updateNow() } }
    }
    package func loomRuntimeWillScheduleActions(_ runtime: LoomRustSession) {}

    func apply(_ environment: LoomApp.Environment, context: LoomUIContext?) {
        userInterfaceLayoutDirection = environment.direction == .rightToLeft ? .rightToLeft : .leftToRight
        reducedMotion = environment.reducedMotion
        if let context {
            dress(context.theme)
            renderer.glassFactory = context.makeGlass
            renderer.glassGroupFactory = context.makeGlassGroup
            (session.environment as? ContextEnvironment)?.refresh(context)
            session.refreshEnvironment()
        }
        session.set(LoomDisplaySettings.motionSlot, .bool(reducedMotion))
        paintBackground()
        present(appearance: true)
    }

    package var aboveNativesInScrolls: Bool {
        get { display.raisesInScrolls }
        set { if display.raisesInScrolls != newValue { display.raisesInScrolls = newValue; needsLayout = true } }
    }
    package var theme: LoomTheme { base }
    package var backgroundToken: String { didSet { paintBackground() } }
    private func paintBackground() { display.backgroundColor = text.theme.colorOrNil(.token(backgroundToken)) }

    private let themeListeners = LoomThemeListeners()
    package var loomBackingScale: LoomApp.Value { .double(text.scale) }
    package func loomObserveTheme(_ changed: @escaping () -> Void) -> () -> Void { themeListeners.add(changed) }
    private func dress(_ theme: LoomTheme) {
        let changes = base.identity != theme.identity || base.isDark != theme.isDark
        defer { if changes { themeListeners.notify() } }
        base = theme
        tokens.read(from: session)
        text.theme = theme.applyingDocumentTokens(session.document.meta, state: tokens.value)
        renderer.theme = text.theme
    }

    package var liftsContentOverMedia = false { didSet { if liftsContentOverMedia != oldValue { needsLayout = true } } }
    package var pagerBlocksSwipeBack: Bool {
        updateNow()
        return session.handle?.observe([.string("pagerBlocksSwipeBack")])?.firstFlag == true
    }
    package var pausesWhenInactive = false { didSet { if pausesWhenInactive != oldValue { syncInactivePause() } } }
    private weak var followedWindow: NSWindow?
    let thumbLenses = LoomThumbLenses()
    func windowStateChanged() {
        syncInactivePause()
        renderer.setWindowInactive(loomWindowState(LoomMaterialTemplates.isInactiveWindow) ?? false)
        guard renderer.dustFrozen != freezesWindowParticles || session.document.uses(.glassWave) else { return }
        renderer.dustFrozen = freezesWindowParticles
        needsLayout = true
    }
    private func syncInactivePause() {
        if pausesWhenInactive, window?.isKeyWindow == false {
            for plane in planes { LoomInactivePauseTree.pauseRepeating(in: plane, store: renderer) }
        } else {
            for layer in renderer.pausedLayers.allObjects { layer.resumeAnimations() }
            renderer.pausedLayers.removeAllObjects()
        }
    }

    package override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        _ = LoomWindowActivity.shared.follow(window, insteadOf: followedWindow, for: self)
        followedWindow = window
        windowStateChanged()
        renderer.space = LoomRasterSpace.of(window)
        display.frameView = window == nil || isHiddenOrHasHiddenAncestor ? nil : self
        if window != nil { needsLayout = true } else { closeWindowOverlays() }
        focusWatch = makeHostField == nil ? nil : window?.observe(\.firstResponder) { [weak self] _, _ in
            if Thread.isMainThread { self?.publishFocusedField() } else { DispatchQueue.main.async { self?.publishFocusedField() } }
        }
        windowAttachment &+= 1; onWindowChange?(.attachment(window))
    }

    package override func viewDidHide() { super.viewDidHide(); display.frameView = nil; onHostHide?() }
    package override func viewDidUnhide() { super.viewDidUnhide(); display.frameView = self; needsLayout = true; onHostUnhide?() }
    package override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        renderer.space = LoomRasterSpace.of(window)
        needsLayout = true
        if let window { onWindowChange?(.backingProperties(window)) }
    }
    package var onHostLayout: (() -> Void)?, onWindowWillChange: ((NSWindow?) -> Void)?, onHostScrollWheel: ((LoomPlatformEvent) -> Bool)?
    package override func layout() {
        super.layout()
        presenting = true
        defer { presenting = false }
        for _ in 0 ..< 3 {
            asked = false
            present()
            if !asked, !session.hasPendingChanges { break }
        }
        onHostLayout?()
        guard asked else { return }
        asked = false
        DispatchQueue.main.async { [weak self] in self?.needsLayout = true }
    }
    package override func viewWillMove(toWindow next: NSWindow?) {
        if next !== window { onWindowWillChange?(next) }
        super.viewWillMove(toWindow: next)
    }
    package var hasPendingUpdate: Bool { needsLayout || session.hasPendingChanges }
    package func updateNow() {
        if session.hasPendingChanges { needsLayout = true }
        if needsLayout { layoutSubtreeIfNeeded() }
    }

    package func interactiveRegion(at point: CGPoint) -> (id: String, frame: CGRect)? {
        guard self.page?.closed == false, let page = session.handle, var hit = page.observe([.string("tap"), .double(point.x), .double(point.y)]),
              let key = hit.integer(8), hit.integer(4) != nil, hit.double() != nil, hit.double() != nil, let frame = hit.rect(),
              var name = page.observe([.string("elementName"), .int(Int(truncatingIfNeeded: key))]), let id = name.text(), !id.isEmpty else { return nil }
        return (id, frame)
    }

    package func shake(id: String, silent: Bool) {
        if let field = hostField(id: id) { return field.input.shake(silent: silent) }
        shakeLayers(id: id)
        if silent { send([.int(16), .string(id), .int(2)]) }
        else {
            if session.document.has(.textField) { _ = focusField(id: id, selectAll: true) }
            LoomView.beep()
        }
    }
    package func shakeWhole(id: String) {
        shakeLayers(id: id)
        LoomView.beep()
    }
    private func shakeLayers(id: String) {
        updateNow()
        namedLayers(id: id, captures: false)?.forEach(LoomView.addShake)
        guard !slots.mounts.isEmpty, var inside = session.handle?.observe([.string("mediaInside"), .string(id)]) else { return }
        while let key = inside.integer(8) {
            if let layer = (slots.mounts[key]?.element.renderObject as? LoomNativeControl)?.view.layer { LoomView.addShake(to: layer) }
        }
    }
    private func hostField(id: String) -> (element: Element, input: LoomNativeTextInput)? {
        guard makeHostField != nil, !id.isEmpty else { return nil }
        updateNow()
        guard var reply = session.handle?.observe([.string("firstEditor"), .string(id)]), let key = reply.integer(8),
              let element = slots.mounts[key]?.element, let input = element.renderObject as? LoomNativeTextInput else { return nil }
        return (element, input)
    }
    private var awaited: (id: String, flash: Bool)?
    package func revealWhenReady(id: String, flash: Bool) {
        awaited = (id, flash)
        DispatchQueue.main.async { [weak self] in self?.revealAwaited() }
    }
    private func revealAwaited() {
        guard let next = awaited else { return }
        awaited = nil
        updateNow()
        if !reveal(id: next.id, animated: true, flash: next.flash), awaited == nil { awaited = next }
    }
    package func measurePage(in size: CGSize) -> CGSize {
        let limits = [size.width, size.height].map { LoomApp.Value.double($0.isFinite ? $0 : -1) }
        var reply = session.handle?.observe([.string("measure")] + limits + [surface[7], .double(text.scale), .double(1), .bool(userInterfaceLayoutDirection == .rightToLeft)])
        return reply?.size() ?? .zero
    }
    package func revealMinimalWhenReady(id: String, edge: String, previous: String?) {
        guard let edge = LoomRevealEdge(rawValue: edge) else { return }
        DispatchQueue.main.async { [weak self] in
            guard let self, page?.closed == false else { return }
            updateNow()
            guard let handle = session.handle else { return }
            let name = Array(id.utf8), anchor = Array((previous ?? "").utf8)
            if loom_scroll_enqueue(handle.id, name, name.count, edge == .top ? 5 : 6, anchor, anchor.count, 0, !reducedMotion, .nan, true).taken { present() }
        }
    }

    private func namedLayers(id: String, captures: Bool = true) -> [LoomPlatformLayer]? {
        guard !id.isEmpty, self.page?.closed == false, let page = session.handle,
              !captures || page.observe([.string("captureAllowed"), .string(id), .bool(true)])?.firstFlag == true,
              var target = page.observe([.string("namedLayer"), .string(id)]), let key = target.integer(8),
              let node = target.integer(4), let ordinal = target.integer(4) else { return nil }
        if LoomFlights.landings.contains(where: { $0.page === self && $0.identity == key }) { return nil }
        if let layer = pins?.layers[key] { return [layer] }
        return display.layers(page: page.id, node: UInt32(node), ordinal: UInt32(ordinal))
    }

    package func attachmentLayer(id: String) -> LoomPlatformLayer? {
        guard let layers = namedLayers(id: id), layers.count == 1 else { return nil }
        return layers.first
    }

    package func snapshot(id: String, scale: CGFloat?) -> LoomPixelImage? {
        let scale = scale ?? text.scale
        guard let layer, let frame = pageRect(id: id, skipHidden: true), LoomElementPicturePlan.fits(frame.size, scale: scale),
              let layers = namedLayers(id: id) else { return nil }
        let shaderFrames = LoomShaders.snapshotFrames(under: layers)
        defer { LoomLayerTransaction.still { shaderFrames.forEach { $0.removeFromSuperlayer() } } }
        return LoomLayerSnapshot.image(of: layers, in: frame, relativeTo: layer, scale: scale)
    }

    package func reveal(id: String, animated: Bool, flash: Bool) -> Bool {
        guard !id.isEmpty, page?.closed == false, let handle = session.handle else { return false }
        let name = Array(id.utf8)
        guard loom_scroll_enqueue(handle.id, name, name.count, 4, [], 0, text.scale, animated && !reducedMotion, .nan, true).taken else { return false }
        present()
        guard session.handle === handle, let frame = pageRect(id: id, skipHidden: true) else { return false }
        if flash { _ = LoomRevealMotion.flash(frame: frame, color: LoomRevealRuntimePlan.lightColor(text.theme), delay: 0, in: content) }
        return true
    }

    private var scrollInsets: (top: CGFloat, bottom: CGFloat)?
    package func setScrollInsets(top: CGFloat, bottom: CGFloat) {
        guard scrollInsets.map({ $0 == (top, bottom) }) != true else { return }
        scrollInsets = (top, bottom)
        needsLayout = true
    }
    package var scrollElasticity = LoomScrollElasticity.automatic {
        didSet { if scrollElasticity != oldValue { session.pointer([.int(23), .bool(scrollElasticity != .none)], window: .zero, flags: 0, time: Date().timeIntervalSince1970) } }
    }
    private var onPageScroll: ((any LoomScrollMetrics) -> Void)?, shownScroll: CGPoint?
    package func followPageScroll(_ report: @escaping (any LoomScrollMetrics) -> Void) { (onPageScroll, shownScroll) = (report, pageScroll?.scrollOffset) }
    private func reportScroll() {
        guard let onPageScroll, page?.closed == false, let scroll = LoomPageScroll(session.handle), scroll.scrollOffset != shownScroll else { return }
        let moved = shownScroll != nil
        shownScroll = scroll.scrollOffset
        if moved { onPageScroll(scroll) }
    }

    private var surface: [LoomApp.Value] {
        var flags = 16 | 16777216 | (1 << 25) | LoomRustPage.hostFlags(session.document, reducedMotion, frozen: renderer.dustFrozen)
        if text.theme.isDark { flags |= 1 }
        if userInterfaceLayoutDirection == .rightToLeft { flags |= 2 }
        if reducedMotion { flags |= 4 }
        if liftsContentOverMedia, media != nil { flags |= 2097152 }
        if makeHostField != nil { flags |= 128 }
        var values: [LoomApp.Value] = [.double(bounds.width), .double(bounds.height), .double(Date().timeIntervalSince1970), .int(1),
                                       .double(text.scale), .int(flags), .null, .int((text.theme.identity &+ shaderGeneration) & Int.max)]
        values += [scrollInsets.map { .double($0.top) } ?? .null, scrollInsets.map { .double($0.bottom) } ?? .null, .list([]),
                   display.providesTextFields ? .list([.double(-2), .bool(true)]) : .null]
        if let style = LoomScrollIndicator.pageStyle(dark: text.theme.isDark) { values += [.null, .null, style] }
        return values
    }

    private func present(appearance: Bool = false) {
        guard let handle = session.handle, page?.closed == false else { return }
        if bounds.isEmpty {
            if session.hasPendingChanges { session.deferFlushForRust(); onUpdate?(LoomMetrics()) }
            return
        }
        if let window, text.scale != window.backingScaleFactor {
            text.scale = window.backingScaleFactor
            renderer.scale = text.scale
            themeListeners.notify()
        }
        if content.bounds.size != bounds.size {
            let previous = content.bounds.size
            for plane in planes { plane.bounds.size = bounds.size }
            onFrameSizeChange?(previous, bounds.size)
            session.publishViewSize(bounds.size)
        }
        let changed = session.hasPendingChanges || session.dirty
        session.deferFlushForRust()
        if tokens.isStale(in: session) { dress(base) }
        var theme = base
        let applied = session.render(surface, [], theme: appearance ? (LoomRustSession.colors(theme), LoomWallpaperMode.packet((theme.wallpaper, theme.wallpaperPhase))) : nil, pins: pins?.prepare())
        guard applied, session.handle === handle else { session.onPagePresentation?(false); return }
        if let provider = theme.wallpaperProvider, session.document.uses(.gradient), handle.observe([.string("needsWallpaper")])?.firstFlag == true {
            let wallpaper = provider()
            (theme.wallpaper, theme.wallpaperPhase, theme.wallpaperProvider) = (wallpaper.mode, wallpaper.phase, nil)
            dress(theme)
            guard session.render(surface, [], theme: (LoomRustSession.colors(theme), LoomWallpaperMode.packet(wallpaper)), pins: pins?.prepare()), session.handle === handle else {
                session.onPagePresentation?(false)
                return
            }
        }
        if catchFlights() {
            guard session.render(surface, [], pins: pins?.prepare()), session.handle === handle else { session.onPagePresentation?(false); return }
        }
        let flying = routeFlights(on: handle.id)
        let changedSlots = session.document.has(.media) || makeHostField != nil ? updateSlots() : false
        let shown = changedSlots != nil && display.present(page: handle.id, scale: text.scale) != .fallback
        if shown, !renderer.liveGlassGroups.isEmpty { renderer.placeGlassGroups() }
        if !shown { releaseSlots(); releaseShaders() }
        let mounted = shown && (changedSlots != true && !appearance || mountSlots())
        if mounted {
            coverLandings(flying, on: handle.id)
            if let lifted = display.liftRoot, lifted.superlayer == nil {
                lifted.prepareLoomContent()
                (lifted.zPosition, lifted.bounds.size) = (3, bounds.size)
                layer?.addSublayer(lifted)
            }
            for (id, element) in artworks where (element.renderObject as? LoomHostedLayer)?.layer.superlayer == nil {
                releaseSlot(element)
                artworks[id] = nil
            }
            pins?.show(on: display)
        }
        if mounted, !opened, window != nil { opened = true; session.setStructuralAnimation(structuralAnimation) }
        thumbLenses.drop(all: false)
        if mounted {
            finishPresentedShaders()
            reportScroll()
            if pausesWhenInactive { syncInactivePause() }
        }
        session.onPagePresentation?(mounted)
        if mounted && changed && page?.closed == false {
            if let awaited { revealWhenReady(id: awaited.id, flash: awaited.flash) }
            onUpdate?(LoomMetrics())
        }
    }

    var isLive: Bool { page?.closed == false }
    var flightView: LoomPlatformView { self }
    var flightSession: LoomRustSession? { session }
    var flightImages: LoomImageSource? { deliveredImages ?? imageSource }
    func showRoutesAgain() { if routesFlights || window == nil { needsLayout = true } else { present() } }

    private func routeFlights(on page: UInt64) -> [LoomFlightRoute] {
        guard !landed.isEmpty || !LoomFlights.landings.isEmpty else { return [] }
        routesFlights = true
        defer { routesFlights = false }
        let (hosts, lifted) = routeLandings(on: page, after: 0)
        LoomLayerTransaction.still {
            for index in 0 ..< max(hosts.count, landed.count) {
                for isForeground in [false, true] {
                    let root = display.root(route: UInt(index), isForeground: isForeground)
                    guard hosts.indices.contains(index), let layer = hosts[index].0.layer else { root.removeFromSuperlayer(); continue }
                    if root.superlayer !== layer { layer.addSublayer(root) }
                    root.position = CGPoint(x: -hosts[index].1.x, y: -hosts[index].1.y)
                    root.zPosition = isForeground ? 1 : 0
                }
            }
        }
        landed = hosts.map(\.0)
        return lifted
    }

    private func releaseFlights() {
        routesFlights = true
        LoomFlights.landings.filter { $0.page === self }.forEach(LoomFlights.land)
        for index in landed.indices { for isForeground in [false, true] { display.root(route: UInt(index), isForeground: isForeground).removeFromSuperlayer() } }
        landed = []
    }

    func refreshPins(_ pins: LoomRowPins) {
        guard page?.closed == false, session.handle != nil else { return }
        if session.dirty || session.hasPendingChanges { return present() }
        guard let changes = pins.prepare(), session.render(surface, [], pins: changes) else { return }
        if session.dirty || session.hasPendingChanges { return present() }
        if changes.changed || pins.transition != nil || pins.glide == nil && !pins.follower.isEmpty {
            LoomLayerTransaction.still { pins.show(on: display, rebind: changes.reset) }
        }
    }

    func placePinnedSlots(_ pins: LoomRowPins) {
        for mount in slots.mounts.values where mount.pin != 0 {
            guard let control = mount.element.renderObject as? LoomNativeControl else { continue }
            let shift = pins.changes.shift(mount.pin) ?? 0
            let frame = control.frame(for: mount.element.frame.offsetBy(dx: 0, dy: shift))
            if let framed = control as? LoomHostFramedControl { framed.slotChanged(frame) }
            else if control.view.frame != frame { control.view.frame = frame }
            if let move = pins.changes.movements[mount.pin], let layer = control.view.layer {
                pins.apply(move, to: layer, shift: shift)
            }
        }
    }

    private func finishPresentedShaders() {
        finishShaders()
        for (id, layer) in shaders where layer.superlayer == nil {
            layer.endShading()
            shaders[id] = nil
        }
        LoomShaders.refreshElementInputs(after: renderer)
    }

    private func releaseShaders() {
        for layer in shaders.values { layer.endShading() }
        shaders.removeAll()
    }

    private func updateSlots() -> Bool? {
        guard let handle = session.handle else { return nil }
        stillSlots = Set(slots.mounts.filter { isStill($0.value) }.keys)
        return slots.update(handle, [.int(Int(NodeKind.media.rawValue))], session.document, [:], still: stillSlots,
                            follows: { ($0.renderObject as? LoomNativeControl)?.followsAncestorOpacity == true }, remove: releaseSlot)
    }
    private func isStill(_ mount: LoomPageSlots.Mount) -> Bool {
        (mount.element.renderObject as? LoomNativeControl).map { !$0.followsAncestorMotion && !$0.followsAncestorTransforms } == true
    }

    private func releaseSlot(_ element: Element) {
        if let hosted = element.renderObject as? LoomHostedLayer {
            element.renderObject = nil
            hosted.setPlayable(false)
            hosted.mount(in: nil)
            hosted.layer.removeFromSuperlayer()
            return
        }
        guard let control = element.renderObject as? LoomNativeControl else { return }
        element.renderObject = nil
        (control as? LoomNativePlaybackControl)?.setPlayable(false)
        undress(control.view)
        control.mountHost.removeFromSuperview()
    }

    private func undress(_ view: LoomPlatformView) {
        followedOpacity.reset(view)
        guard let layer = view.layer else { return }
        LoomLayerTransaction.still {
            layer.zPosition = 0
            if layer.mask?.name == LoomNativeFollow.clipMaskName { layer.mask = nil }
        }
    }

    package var images: LoomImageSource? {
        get { imageSource }
        set {
            guard imageSource !== newValue else { return }
            page?.replacePictures()
            imageSource = newValue
            text.images = newValue
            renderer.images = newValue
            resourcesChanged()
        }
    }
    package var media: LoomNativeControlFactory? {
        get { mediaFactory }
        set { mediaFactory = newValue; releaseSlots(); resourcesChanged() }
    }
    package var hostedLayers: LoomHostedLayerFactory? {
        get { layerFactory }
        set { layerFactory = newValue; renderer.hostedLayers = newValue; releaseSlots(); resourcesChanged() }
    }
    package var mediaMeasure: LoomNativeControlMeasure? {
        get { text.measureMedia }
        set { text.measureMedia = newValue; resourcesChanged() }
    }
    private func resourcesChanged() {
        guard page?.closed == false, session.request([.string("mediaChanged"), .null]) != nil else { return }
        session.dirty = true
        needsLayout = true
    }

    package func invalidateMedia(_ matching: (String) -> Bool) {
        let names = slots.mounts.values.compactMap { matching($0.element.style.image) ? LoomApp.Value.string($0.element.style.image) : nil }
        guard !names.isEmpty, session.request([.string("mediaChanged"), .list(names)]) != nil else { return }
        session.dirty = true
        present()
    }

    package func releaseNative(id: String) -> LoomPlatformView? {
        guard !id.isEmpty, let element = slots.mounts.values.first(where: { $0.element.style.id == id })?.element,
              let control = element.renderObject as? LoomNativeControl else { return nil }
        element.renderObject = nil
        undress(control.view)
        return control.view
    }

    private func releaseSlots() {
        playTracks([:], in: &slotTracks, frameTime: 0, stepped: 0)
        for element in slots.mounts.values.map(\.element) + artworks.values { releaseSlot(element) }
        (slots, artworks, placed) = (LoomPageSlots(), [:], [:])
    }

    private func mountSlots(again: Bool = false) -> Bool {
        var hosted: [(rank: Int, view: LoomPlatformView)] = [], playing: [ObjectIdentifier: LoomSlotPlay] = [:], shown = placed
        placed.removeAll(keepingCapacity: true)
        for (id, mount) in slots.mounts {
            let element = mount.element
            guard page?.closed == false else { return false }
            if let artwork = element.renderObject as? LoomHostedLayer {
                if artwork.playsMedia { artwork.setPlayable(LoomHostedPlayback.shows(element, in: bounds) { $0.frame }) }
                continue
            }
            let isField = element.kind == .textField
            guard let factory = isField ? makeHostField : media else { continue }
            let existing = element.renderObject as? LoomNativeControl
            guard let control = existing ?? factory(element, { [weak self, weak element] value in
                guard let self, let element, element.renderObject != nil else { return }
                if element.kind == .textField {
                    LoomNativeControlChange.apply(value, to: element, in: session) { _ in [] }
                } else if let change = element.style.onChange {
                    session.perform(action: change, on: element, arguments: [value], directInput: true)
                }
            }) else { continue }
            guard page?.closed == false else { return false }
            if existing == nil, let input = control as? LoomNativeTextInput {
                input.onSubmit = { [weak self, weak element] text in
                    guard let self, let element, element.renderObject != nil else { return }
                    LoomNativeControlChange.submit(text, of: element, in: session, field: nil)
                }
            }
            element.renderObject = control
            let place = element.frame, last = existing == nil ? nil : shown.removeValue(forKey: id)
            let style = isField ? element.styleCopy : nil, stamp = LoomHostedStamp(style: isField ? 0 : element.styleStamp, theme: text.theme.identity, size: place.size)
            if LoomHostedRefresh(isStale: last?.stamp != stamp || last?.style != style, resizeOnly: isField).updates(place: place, last: last?.place) {
                control.update(element, theme: text.theme, animated: existing != nil && !isField)
            }
            guard page?.closed == false, element.renderObject === control else { return false }
            let child = control.view, frame = control.frame(for: place)
            if child.superview !== self { addSubview(child) }
            if child.layer == nil { child.wantsLayer = true }
            guard let layer = child.layer else { continue }
            var clips: [ObjectIdentifier] = []
            if let framed = control as? LoomHostFramedControl {
                if last?.frame != frame { framed.slotChanged(frame) }
            } else {
                if child.frame != frame { child.frame = frame }
                clips = LoomView.clipNative(control, at: frame, ancestors: element.parent, isFlipped: isFlipped) { $0.frame }
            }
            placed[id] = (stamp, style, place, frame, clips)
            let level = mount.flags & 8 != 0 ? 2 : mount.isRaised && (display.raisesInScrolls || mount.scrolls.last?.1.isEmpty == true) ? 1 : 0
            if layer.zPosition != CGFloat(level * 2) { LoomLayerTransaction.still { layer.zPosition = CGFloat(level * 2) } }
            hosted.append((level << 32 + mount.rank, child))
            if control.followsAncestorOpacity { followedOpacity.apply(mount.level * Float(element.parent?.style.opacity ?? 1), to: child) }
            else if let opacity = mount.pathOpacity { followedOpacity.apply(Float(opacity), to: child) }
            else { followedOpacity.reset(child) }
            let tracks = mount.tracks.filter { $0.kind != 9 || control.followsAncestorOpacity }
            if layer.mask == nil, tracks.contains(where: { $0.kind == 7 || $0.kind == 8 }) {
                let mask = CAShapeLayer()
                (mask.name, mask.frame) = (LoomNativeFollow.clipMaskName, layer.bounds)
                if tracks.contains(where: { $0.kind == 7 }) { mask.backgroundColor = CGColor.black }
                layer.mask = mask
            }
            if mount.pose != nil || !tracks.isEmpty { playing[ObjectIdentifier(child)] = (control, nil, mount.pose, tracks, nativeAnchor(of: control)) }
        }
        let now = Date().timeIntervalSince1970
        playTracks(playing, in: &slotTracks, frameTime: now, stepped: now)
        if let ordered = HostedPaintOrder.restacked(subviews, hosted: hosted) { subviews = ordered }
        if !again, slots.mounts.contains(where: { isStill($1) && !$1.isAtRest && !stillSlots.contains($0) }) { return updateSlots() != nil && mountSlots(again: true) }
        return true
    }

    package private(set) var menuEvent: NSEvent?
    package var onHostPointerMove: ((CGPoint?) -> Void)?
    package var onHostPrimaryPointer: ((NSEvent, CGPoint) -> Bool)?, onHostSecondaryPointer: ((NSEvent, CGPoint) -> Bool)?
    package var hostHitTest: ((CGPoint, () -> NSView?) -> NSView?)?, horizontalScrollClaim: ((CGPoint) -> Bool)?
    package var dragThreshold = LoomPressTravel.dragThreshold
    package func consumesHorizontalScroll(atWindowPoint point: CGPoint) -> Bool { horizontalScrollClaim?(point) == true }
    private func hostTakes(_ event: NSEvent) -> Bool { onHostPrimaryPointer?(event, convert(event.locationInWindow, from: nil)) == true }
    package var tracksPointerInActiveApp = false { didSet { if tracksPointerInActiveApp != oldValue { updateTrackingAreas() } } }
    package var tracksPointerDuringDrag = false { didSet { if tracksPointerDuringDrag != oldValue { updateTrackingAreas() } } }
    package var pointerTrackingRects: [CGRect]? { didSet { if pointerTrackingRects != oldValue { updateTrackingAreas() } } }

    func hostField(_ identity: UInt64) -> LoomNativeTextInput? { slots.mounts[identity]?.element.renderObject as? LoomNativeTextInput }
    private var focusedField: Element? {
        guard makeHostField != nil, let view = window?.firstResponder as? NSView else { return nil }
        return slots.mounts.values.first { mount in
            (mount.element.renderObject as? LoomNativeTextInput).map { view === $0.responder || view.isDescendant(of: $0.view) } == true
        }?.element
    }
    private func publishFocusedField() {
        guard page?.closed == false else { return }
        let id = focusedFieldId ?? ""
        guard session.document.slot(named: FocusPlan.focusedFieldSlot) != nil, session.value(of: FocusPlan.focusedFieldSlot) != .string(id) else { return }
        session.set(FocusPlan.focusedFieldSlot, .string(id))
        needsLayout = true
    }

    package override func updateTrackingAreas() {
        super.updateTrackingAreas()
        tracking.forEach(removeTrackingArea)
        var options: NSTrackingArea.Options = [.mouseMoved, .mouseEnteredAndExited, tracksPointerInActiveApp ? .activeInActiveApp : .activeInKeyWindow]
        if tracksPointerDuringDrag { options.insert(.enabledDuringMouseDrag) }
        if pointerTrackingRects == nil { options.insert(.inVisibleRect) }
        tracking = (pointerTrackingRects ?? [.zero]).map { NSTrackingArea(rect: $0, options: options, owner: self) }
        tracking.forEach(addTrackingArea)
    }

    @discardableResult private func pointer(_ kind: Int, _ event: NSEvent, _ extra: [LoomApp.Value]) -> Bool {
        guard page?.closed == false else { return false }
        var p = convert(event.locationInWindow, from: nil)
        if kind == 3, !bounds.contains(p) { p = CGPoint(x: bounds.midX, y: bounds.midY) }
        let input: [LoomApp.Value] = [.int(kind), .double(p.x), .double(p.y)] + extra
        guard let answer = session.pointer(input, window: event.locationInWindow, flags: event.modifierFlags.rawValue, time: Date().timeIntervalSince1970, threshold: dragThreshold) else {
            page?.sourceFailed(PageFailure(.refused, .action))
            return true
        }
        if kind < 2 { held?.work.cancel(); held = nil } else if kind == 6 { held?.point = p }
        if answer.hold >= 0 {
            let work = DispatchWorkItem { [weak self, window = event.locationInWindow, flags = event.modifierFlags.rawValue] in
                guard let self, let point = held?.point, self.window != nil else { return }
                if session.pointer([.int(12), .double(point.x), .double(point.y)], window: window, flags: flags, time: Date().timeIntervalSince1970)?.changed == true { needsLayout = true }
            }
            held = (work, p)
            LoomView.scheduleLongPressWork(answer.hold, work)
        }
        if answer.flags & 1 != 0 {
            if answer.flags & 32 != 0 {
                send([.int(16), .null, .double(p.x), .double(p.y), .int(event.clickCount), .bool(event.modifierFlags.contains(.shift))])
            }
            if acceptsFirstResponder { window?.makeFirstResponder(self) }
        }
        if reveal != nil || (kind == 3 && event.scrollingDeltaX != 0 && answer.changed) { noteReveal() }
        LoomHostCursor.named(answer.cursor)?.set()
        if answer.changed { needsLayout = true }
        return answer.flags & 4 != 0
    }

    private func dropReveal() {
        for entry in rowIcons.values { entry.icon.setPlaying(false) }
        rowIcons.removeAll()
        if reveal != nil { reveal = nil; onRevealChange?(nil) }
    }
    private func noteReveal() {
        guard var reply = session.handle?.observe([.string("openRow"), .bool(makeRevealIcon != nil)]),
              let flags = reply.byte(), flags & 1 != 0, let id = reply.text() else { dropReveal(); return }
        if flags & 16 != 0 { LoomSystemHapticPerformer().perform(.alignment, timing: .now) }
        if let icons = LoomRevealIcon.buttons(&reply, makeRevealIcon, text.scale, &rowIcons, &rowIconSerial) {
            _ = session.accept([.string("rowIcons"), .list(icons)])
        }
        let previous = reveal?.id
        reveal = (flags, id)
        if previous != id { onRevealChange?(id) }
    }
    package func closeReveal(animated: Bool) {
        guard reveal != nil, session.accept([.string("closeRows"), .double(Date().timeIntervalSince1970), .bool(animated && !reducedMotion), .bool(false)]) != nil else { return }
        noteReveal()
        needsLayout = true
    }
    package override func mouseDown(with event: NSEvent) { if !hostTakes(event) { pointer(0, event, [.int(event.clickCount)]) } }
    package override func rightMouseDown(with event: NSEvent) {
        if onHostSecondaryPointer?(event, convert(event.locationInWindow, from: nil)) == true { return }
        menuEvent = event
        defer { menuEvent = nil }
        if !pointer(15, event, []) { super.rightMouseDown(with: event) }
    }
    package override func menu(for event: NSEvent) -> NSMenu? {
        guard var reply = session.handle?.observe([.string("selectionMenu")]), let count = reply.count(), count > 0 else { return nil }
        let menu = NSMenu()
        for index in 0..<count {
            guard let group = reply.byte(), let label = reply.text(), let action = reply.text() else { return nil }
            if index > 0 && group != 0 { menu.addItem(.separator()) }
            menu.addItem(withTitle: label, action: NSSelectorFromString(action), keyEquivalent: "").target = self
        }
        return menu
    }
    package override func mouseUp(with event: NSEvent) { if !hostTakes(event) { pointer(1, event, [.null, .bool(false)]) } }
    package override func mouseDragged(with event: NSEvent) { if !hostTakes(event) { pointer(6, event, [.double(dragThreshold)]) } }
    package override func mouseMoved(with event: NSEvent) {
        if isCoveredByViewAbove(at: event.locationInWindow) { return hovers ? mouseExited(with: event) : () }
        hovers = true
        if !(tracksPointerDuringDrag && LoomView.primaryButtonDown()) { pointer(2, event, [.null, .bool(false)]) }
        onHostPointerMove?(convert(event.locationInWindow, from: nil))
    }
    package override func mouseEntered(with event: NSEvent) { mouseMoved(with: event) }
    package override func mouseExited(with event: NSEvent) {
        hovers = false
        onHostPointerMove?(nil)
        guard page?.closed == false else { return }
        for left: [LoomApp.Value] in [[.int(2)], [.int(2), .null]] where session.pointer(left, window: event.locationInWindow, flags: event.modifierFlags.rawValue, time: Date().timeIntervalSince1970)?.changed == true { needsLayout = true }
    }
    package override func scrollWheel(with event: NSEvent) {
        if shouldScroll?(event) == false || onHostScrollWheel?(event) == true { return }
        if !isTrackingReveal, let allowsRevealDirection, abs(event.scrollingDeltaX) > abs(event.scrollingDeltaY),
           !allowsRevealDirection(event.isDirectionInvertedFromDevice ? event.scrollingDeltaX : -event.scrollingDeltaX) {
            return super.scrollWheel(with: event)
        }
        let raw = event.rawScrollDelta
        if !pointer(3, event, [.double(event.scrollingDeltaX), .double(event.scrollingDeltaY),
                               .int(Int(event.eventPhase.rawValue)), .int(Int(event.eventMomentum.rawValue)),
                               .bool(event.hasPreciseScrollingDeltas), .int(Int(event.eventModifiers.rawValue)),
                               .bool(event.isDirectionInvertedFromDevice), .double(raw.x), .double(raw.y),
                               .int(raw.count), .double(event.timestamp)]) { super.scrollWheel(with: event) }
    }
    package override func magnify(with event: NSEvent) {
        if !pointer(16, event, [.bool(false), .int(Int(event.eventPhase.rawValue)), .double(event.magnification)]) { super.magnify(with: event) }
    }
    package override func rotate(with event: NSEvent) {
        if !pointer(16, event, [.bool(true), .int(Int(event.eventPhase.rawValue)), .double(Double(event.rotation))]) { super.rotate(with: event) }
    }
    private func drop(_ info: NSDraggingInfo, _ phase: String) -> Bool {
        guard page?.closed == false else { return false }
        let p = convert(info.draggingLocation, from: nil)
        return session.drop(LoomDropContents(info), phase: phase, at: p)
    }
    package override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { draggingUpdated(sender) }
    package override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { drop(sender, "over") ? .copy : [] }
    package override func draggingExited(_ sender: NSDraggingInfo?) { if let sender { _ = drop(sender, "leave") } }
    package override func performDragOperation(_ sender: NSDraggingInfo) -> Bool { drop(sender, "land") }
}

extension LoomMacPageView: LoomHitRoutingHost {
    var ownHit: LoomPlatformView { self }
    var isHosted: Bool { superview != nil }
    func takesClick(at p: CGPoint) -> Bool {
        text.theme.colorOrNil(.token(backgroundToken)).map { $0.alpha > 0 } == true
            || pageTakesClick(at: p)
    }
}

extension LoomMacPageView: LoomPageView, LoomHorizontalScrollConsumer, NSTextInputClient, WindowTextEditor, NSUserInterfaceValidations {
    package var selectedPageText: (id: String, range: NSRange, text: String)? {
        guard var reply = session.handle?.observe([.string("selectionCopy"), .bool(true)]),
              let id = reply.text(), let start = reply.count(), let text = reply.text() else { return nil }
        return (id, NSRange(location: start, length: text.utf16.count), text)
    }
    package func clearTextSelection(inID id: String) {
        if session.handle?.observe([.string("selectionCopy"), .string(id), .bool(true)])?.firstFlag == true { needsLayout = true }
    }
    package var isEditable: Bool { editing != nil }
    private var firstEditor: UInt64? {
        guard page?.closed == false, NodeKind.pageEditors.contains(where: session.document.has),
              var reply = session.handle?.observe([.string("firstEditor")]) else { return nil }
        return reply.integer(8)
    }
    package var hasTextInput: Bool { firstEditor != nil }
    package func firstTextInputResponder() -> LoomPlatformResponder? {
        if makeHostField != nil { updateNow() }
        if focusedField != nil { return window?.firstResponder }
        guard let id = firstEditor else { return nil }
        if let input = hostField(id) { return input.responder }
        return isEditable || send([.int(16), .int(Int(truncatingIfNeeded: id)), .int(0)]) ? self : nil
    }
    package var focusedFieldId: String? {
        if let field = focusedField { return LoomFocusTraversal.fieldId(field) }
        return window?.firstResponder === self ? typedField.flatMap { $0.id.isEmpty ? nil : $0.id } : nil
    }
    package var hasEnteredText: Bool {
        if slots.mounts.values.contains(where: { $0.element.kind == .textField && !$0.element.style.text.isEmpty }) { return true }
        guard var reply = editing?.body, let text = reply.text(), reply.count() != nil, let anchor = reply.count(), let caret = reply.count() else { return false }
        return !text.isEmpty || max(anchor, caret) > 0
    }
    private var typedField: (id: String, isSecret: Bool)? {
        guard let id = editing?.id, var reply = session.handle?.observe([.string("editing"), id, .string("paste")]),
              let name = reply.text(), let secret = reply.byte() else { return nil }
        return (name, secret == 1)
    }
    package func paste(_ text: String) -> Bool {
        guard session.hasHandler("paste"), let id = focusedFieldId else { return false }
        return handleTaking("paste", [.string(id), .string(focusedField == nil && typedField?.isSecret == true ? "" : text)])
    }
    package func textInputResponder(id: String) -> LoomPlatformResponder? {
        if let field = hostField(id: id) { return field.element.style.disabled ? nil : field.input.responder }
        return !id.isEmpty && send([.int(16), .string(id), .int(0)]) ? self : nil
    }
    package func focusField(id: String, selectAll: Bool) -> Bool {
        guard !id.isEmpty, let window else { return false }
        if let field = hostField(id: id) {
            guard !field.element.style.disabled, window.makeFirstResponder(field.input.responder) else { return false }
            if selectAll { _ = window.firstResponder?.tryToPerform(#selector(NSText.selectAll(_:)), with: nil) }
            return true
        }
        guard send([.int(16), .string(id), .int(selectAll ? 1 : 0)]) else { return false }
        return window.makeFirstResponder(self)
    }

    @discardableResult func send(_ event: [LoomApp.Value], editor: LoomApp.Value? = nil) -> Bool {
        guard page?.closed == false, var reply = session.input(event, surface: surface, editor: editor),
              let flags = reply.byte() else { return false }
        needsLayout = true
        return flags & 1 != 0
    }

    @discardableResult private func traverse(forward: Bool) -> Bool {
        let moved = send([.int(5), .bool(forward)])
        if makeHostField != nil {
            updateNow()
            if let field = editing?.field, let input = hostField(field) { window?.makeFirstResponder(input.responder) }
        }
        return moved
    }

    private var editing: (id: LoomApp.Value, field: UInt64, body: LoomRustReader)? {
        guard page?.closed == false, let handle = session.handle, var reply = handle.observe([.string("editing")]),
              let lease = reply.integer(8), let size = reply.count(), size > 48, let field = reply.integer(8) else { return nil }
        return (.list([handle.id, field, lease].map { .int(Int(truncatingIfNeeded: $0)) }), field, reply)
    }

    private func sceneKey(_ event: NSEvent) -> Bool {
        guard session.document.uses(.physics, .scene3d), let handle = session.handle else { return false }
        let name = LoomApp.Value.string(LoomPlugins.keyName(event))
        let modifiers = Int(event.eventModifiers.rawValue >> 17 & 15) | (event.isARepeat ? 32 : 0)
        guard var reply = handle.observe([.string("gameKey"), name, .int(modifiers)]), let taken = reply.byte() else { return false }
        if taken == 1 { session.dirty = true; needsLayout = true }
        if reply.byte() == 1, session.handle("key", [name, .bool(true)], directInput: true) { return true }
        return taken == 1
    }

    private func releaseKeys(_ event: NSEvent?) -> Bool {
        guard session.document.uses(.physics, .scene3d),
              var reply = session.handle?.observe([.string("gameKey"), event.map { .string(LoomPlugins.keyName($0)) } ?? .null]) else { return false }
        let taken = reply.byte() == 1
        while let event = reply.text(), let args = reply.values() { session.handle(event, args) }
        return taken
    }

    package override func keyUp(with event: NSEvent) {
        if !releaseKeys(event) { super.keyUp(with: event) }
    }

    package override func resignFirstResponder() -> Bool {
        guard super.resignFirstResponder() else { return false }
        _ = releaseKeys(nil)
        send([.int(16), .null])
        return true
    }

    package override func keyDown(with event: NSEvent) {
        guard allowsKeys else { return }
        if let edit = editing {
            if !hasMarkedText() {
                let letter = event.charactersIgnoringModifiers.map(LoomApp.Value.string) ?? .null
                if send([.int(11), .int(Int(event.keyCode)), letter, .int(Int(event.eventModifiers.rawValue))], editor: edit.id) { return }
            }
            interpretKeyEvents([event])
        } else if sceneKey(event) {
            return
        } else if event.keyCode == 48 {
            traverse(forward: !event.modifierFlags.contains(.shift))
        } else if let name = LoomView.shortcutKeyName(event), send([.int(4), .string(name), .bool(event.isARepeat)]) {
            return
        } else { super.keyDown(with: event) }
    }

    package override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard window?.firstResponder === self, event.modifierFlags.contains(.command), let edit = editing else { return super.performKeyEquivalent(with: event) }
        let letter = event.charactersIgnoringModifiers.map(LoomApp.Value.string) ?? .null
        return send([.int(11), .int(Int(event.keyCode)), letter, .int(Int(event.eventModifiers.rawValue))], editor: edit.id) || super.performKeyEquivalent(with: event)
    }

    @discardableResult private func command(_ selector: Selector) -> Bool {
        guard let edit = editing else {
            guard selector == #selector(copy(_:)), var reply = session.handle?.observe([.string("selectionCopy")]),
                  let text = reply.text() else { return false }
            LoomHostPasteboard.copy(text)
            return true
        }
        let name = NSStringFromSelector(selector)
        switch name {
        case "insertTab:", "insertBacktab:": return traverse(forward: name == "insertTab:")
        case "paste:", "pasteAsPlainText:":
            guard let text = LoomHostPasteboard.text else { return false }
            return send([.int(13), .string(text)], editor: edit.id)
        default:
            return send([.int(11), .string(""), .string(name), .int(0)], editor: edit.id)
        }
    }

    package override func doCommand(by selector: Selector) { if !command(selector) { super.doCommand(by: selector) } }
    package override func tryToPerform(_ action: Selector, with object: Any?) -> Bool { command(action) || super.tryToPerform(action, with: object) }
    package func validateUserInterfaceItem(_ item: NSValidatedUserInterfaceItem) -> Bool {
        guard let selector = item.action else { return false }
        guard let id = editing?.id else {
            return selector == #selector(copy(_:)) && session.handle?.observe([.string("selectionMenu")]) != nil
        }
        var reply = session.handle?.observe([.string("editing"), id, .string(NSStringFromSelector(selector))])
        return reply?.byte() == 1
    }
    @objc func cut(_ sender: Any?) { command(#selector(cut(_:))) }
    @objc func copy(_ sender: Any?) { command(#selector(copy(_:))) }
    @objc func paste(_ sender: Any?) { command(#selector(NSText.paste(_:))) }
    @objc func undo(_ sender: Any?) { command(#selector(undo(_:))) }
    @objc func redo(_ sender: Any?) { command(#selector(redo(_:))) }
    @objc(delete:) func deleteSelection(_ sender: Any?) { command(#selector(deleteSelection(_:))) }
    package override func selectAll(_ sender: Any?) { command(#selector(selectAll(_:))) }

    private func edit(_ raw: Any, _ range: NSRange, marking selected: NSRange? = nil) {
        defer { if selected == nil { composition = nil } }
        guard let text = raw as? String ?? (raw as? NSAttributedString)?.string, let id = editing?.id,
              composition == nil || composition == id else { composition = nil; return }
        var input: [LoomApp.Value] = [.int(selected == nil ? 12 : 14), .string(text)]
        if let range = Range(range) { input += [.int(range.lowerBound), .int(range.upperBound)] }
        if let selected, let span = Range(selected) { input += [.int(span.lowerBound), .int(span.upperBound)] }
        if send(input, editor: id), selected != nil { composition = id }
    }
    package func insertText(_ string: Any, replacementRange: NSRange) { edit(string, replacementRange) }
    package func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) { edit(string, replacementRange, marking: selectedRange) }
    package func unmarkText() {
        if let composition { send([.int(15)], editor: composition) }
        composition = nil
    }
    package func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }
    private var ranges: (selected: NSRange, marked: NSRange)? {
        guard var reply = editing?.body, reply.text() != nil, reply.count() != nil,
              let anchor = reply.count(), let caret = reply.count(), let from = reply.count(), let to = reply.count(), to >= from else { return nil }
        return (NSRange(location: min(anchor, caret), length: abs(caret - anchor)),
                NSRange(location: from == UInt32.max ? NSNotFound : from, length: to - from))
    }
    package func hasMarkedText() -> Bool { markedRange().location != NSNotFound }
    package func markedRange() -> NSRange { ranges?.marked ?? NSRange(location: NSNotFound, length: 0) }
    package func selectedRange() -> NSRange { ranges?.selected ?? NSRange(location: NSNotFound, length: 0) }
    package func attributedSubstring(forProposedRange range: NSRange, actualRange: NSRangePointer?) -> NSAttributedString? {
        guard let id = editing?.id, let span = Range(range),
              var reply = session.handle?.observe([.string("editing"), id, .string("substring"), .int(span.lowerBound), .int(span.upperBound)]),
              let location = reply.count(), let length = reply.count(), let text = reply.text() else { return nil }
        actualRange?.pointee = NSRange(location: location, length: length)
        return NSAttributedString(string: text)
    }
    package func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        guard let window, let span = Range(range), let id = editing?.id, let handle = session.handle else { return .zero }
        var reply = handle.observe([.string("editing"), id, .int(span.lowerBound), .int(span.upperBound)])
        if reply == nil { reply = handle.observe([.string("editing"), id, .string("bounds")]) }
        guard let box = reply?.rect() else { return .zero }
        if let start = reply?.count(), let length = reply?.count() {
            actualRange?.pointee = NSRange(location: start, length: length)
        } else { actualRange?.pointee = range }
        return window.convertToScreen(convert(box, to: nil))
    }
    package func characterIndex(for screenPoint: NSPoint) -> Int {
        guard let window, let id = editing?.id else { return NSNotFound }
        let p = convert(window.convertPoint(fromScreen: screenPoint), from: nil)
        var reply = session.handle?.observe([.string("editing"), id, .double(p.x), .double(p.y), .null])
        return reply?.count() ?? NSNotFound
    }
}
