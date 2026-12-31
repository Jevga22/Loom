import AppKit
import CLoomBridge
import CLoomMacDisplay
import LoomApp
import LoomBridge
import LoomCore
import LoomCoreAnimationCA

package final class LoomMacPageView: NSView, LoomRuntimeDelegate {
    private weak var page: Page?
    let session: LoomRustSession
    package var windowAttachment: UInt64 = 0
    package var onUpdate: ((LoomMetrics) -> Void)?, onWindowChange: ((LoomWindowChange) -> Void)?
    package var onFrameSizeChange: ((CGSize, CGSize) -> Void)?
    package var onHostHide: (() -> Void)?, onHostUnhide: (() -> Void)?
    package var shouldScroll: ((LoomPlatformEvent) -> Bool)?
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
    private let display: LoomMacDisplay
    private(set) var pins: LoomRowPins?
    private let renderer: LoomPageLayers
    private var imageSource: LoomImageSource?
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
    private var slots = LoomPageSlots()
    private var tracking: NSTrackingArea?
    private var reducedMotion = false
    private var composition: LoomApp.Value?

    init(page: Page, document: Document, context: LoomUIContext, values: [String: LoomApp.Value], frame: CGRect, images: LoomImageSource?,
         media: LoomNativeControlFactory? = nil, mediaMeasure: LoomNativeControlMeasure? = nil, layers: LoomHostedLayerFactory? = nil, source: LoomImageSource? = nil, trust: LoomTrust = .app) {
        self.page = page
        imageSource = source
        layerFactory = layers
        mediaFactory = document.has(.media) ? media ?? context.makeNativeControl : nil
        let environment = ContextEnvironment(context)
        text = TextSystem(theme: context.theme)
        text.images = source
        text.measureMedia = mediaMeasure
        text.measureNativeControl = context.measureNativeControl
        environment.textSystem = text
        session = LoomRustSession(document: document, environment: environment, initialState: values,
                                  lazy: context.virtualizesLists, libraries: context.libraries, trust: trust,
                                  maximumElements: context.maximumElements,
                                  spanTextLayout: environment, text: text, pageRules: context.pageRules, mode: .direct)
        display = LoomMacDisplay(root: content, enabled: true)
        renderer = LoomPageLayers(theme: context.theme, root: content)
        renderer.textSystem = text
        renderer.scale = text.scale
        renderer.trust = trust
        renderer.images = source
        renderer.hostedLayers = layers
        renderer.glassFactory = context.makeGlass
        renderer.glassGroupFactory = context.makeGlassGroup
        display.providesTextFields = context.makeNativeControl != nil && context.nativeControls.contains(.textField)
        super.init(frame: frame)
        if document.hasRowPins { pins = LoomRowPins(view: self) }
        wantsLayer = true
        layerContentsRedrawPolicy = .never
        for plane in [display.lowerRoot, content, display.upperRoot] {
            plane.prepareLoomContent()
            layer?.addSublayer(plane)
        }
        session.delegate = self
        renderer.hostView = self
        renderer.loadShaders(of: document) { [weak self] in
            self?.shaderGeneration &+= 1
            self?.needsLayout = true
        }
        finishShaders = display.bindShaders(passthrough: true)
        display.afterPresent = { [weak self] in self?.finishPresentedShaders() }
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
        if document.uses(.scene3d) {
            display.sceneModel = LoomPlugins.sceneModel
            display.sceneChanged = { [weak self] in self?.resourcesChanged() }
        }
        session.onPageRetired = { [weak self, weak page] in
            self?.display.frameView = nil
            self?.pinRows(to: nil)
            self?.dropReveal()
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
                    guard let element = reader.hostedLeaf(size: frame.size), element.kind == .particles else { return nil }
                    let layer = LoomLayer()
                    layer.bounds.size = frame.size
                    renderer.applyEmitter(layer, element, hosted: true)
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
                                                   textFlags, slides: loom_page_text_slides(page.id, instance))
                }
                let label = CATextLayer()
                guard let leaf = reader.hostedLeaf() else { return label }
                let runs = leaf.textRuns
                guard !runs.hasSpoiler else { return label }
                label.string = LoomSpanShaper.attributed(runs.rich, font: leaf.style.font, color: leaf.style.foreground,
                                                        theme: text.theme, resolvesInk: true)?.text
                return label
            }
            if resource == .media, let element = slots.mounts[identity]?.element {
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
            if let images = images ?? imageSource, images.handles(name) {
                let request = images.loadImage(name, size: frame.size, scale: text.scale) { [weak self, weak layer] image, animated in
                    guard let layer else { return }
                    layer.contents = image
                    if animated, image != nil, self?.reducedMotion == false {
                        let fade = CABasicAnimation(keyPath: "contents")
                        fade.duration = LoomSourceImageState<CGImage>.arrivalFade
                        layer.add(fade, forKey: "contents")
                    }
                }
                layer.setValue(request, forKey: "loomMediaRequest")
            } else if resource == .picture, !name.isEmpty, let page = session.handle {
                var unused: UInt8 = 0
                guard let bytes = try? loom_page_element_into(page.id, instance, &unused, 0).bytes() else { return layer }
                var reader = LoomRustReader(bytes), style = Style()
                guard let leaf = reader.readLeaf(into: &style) else { return layer }
                let theme = text.theme
                let fallback = LoomSymbolStyle.fallback(style.leafImage.symbol, name: name)
                layer.contentsGravity = ImageLayer.gravity(style.leafImage.mode)
                let picture = ImageLayer.resolvePlain(style, font: leaf.font, foreground: leaf.foreground, name: fallback ?? name,
                    symbolFallback: fallback, size: frame.size, scale: text.scale, theme: theme, space: nil, tint: ImageLayer.ownTint(style, theme: theme))
                layer.contentsCenter = picture?.center ?? ImageLayer.fullCenter
                layer.contents = picture?.image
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
    package var allowsHitTest: ((CGPoint) -> Bool)?
    package override func hitTest(_ point: CGPoint) -> LoomPlatformView? { allowsHitTest?(convert(point, from: superview)) == false ? nil : super.hitTest(point) }
    package override var acceptsFirstResponder: Bool { true }
    package var firstMouse: ((LoomPlatformEvent?) -> Bool)?
    package override func acceptsFirstMouse(for event: NSEvent?) -> Bool { firstMouse?(event) ?? true }
    package var loomCallOrigin: AnyObject { self }
    package func loomRuntime(_ runtime: LoomRustSession, emitted name: String, args: [LoomApp.Value]) { page?.emit(name, args) }
    package func loomRuntimeNeedsFlush(_ runtime: LoomRustSession) { needsLayout = true }
    package func loomRuntimeWillScheduleActions(_ runtime: LoomRustSession) {}

    func apply(_ environment: LoomApp.Environment, context: LoomUIContext?) {
        userInterfaceLayoutDirection = environment.direction == .rightToLeft ? .rightToLeft : .leftToRight
        reducedMotion = environment.reducedMotion
        if let context {
            text.theme = context.theme
            renderer.theme = context.theme
            renderer.glassFactory = context.makeGlass
            renderer.glassGroupFactory = context.makeGlassGroup
            (session.environment as? ContextEnvironment)?.refresh(context)
            session.refreshEnvironment()
        }
        session.set(LoomDisplaySettings.motionSlot, .bool(reducedMotion))
        let background = session.document.meta["background"]?.asString ?? "background"
        display.backgroundColor = text.theme.colorOrNil(.token(background))
        present(appearance: true)
    }

    package override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        renderer.space = LoomRasterSpace.of(window)
        display.frameView = window == nil || isHiddenOrHasHiddenAncestor ? nil : self
        if window != nil { needsLayout = true }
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
    package override func layout() { super.layout(); present() }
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

    private func namedLayers(id: String) -> [LoomPlatformLayer]? {
        guard !id.isEmpty, self.page?.closed == false, let page = session.handle,
              page.observe([.string("captureAllowed"), .string(id), .bool(true)])?.firstFlag == true,
              var target = page.observe([.string("namedLayer"), .string(id)]), let key = target.integer(8),
              let node = target.integer(4), let ordinal = target.integer(4) else { return nil }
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
    package func setScrollInsets(top: CGFloat, bottom: CGFloat) { scrollInsets = (top, bottom); needsLayout = true }

    private var surface: [LoomApp.Value] {
        var flags = 16 | 16777216 | (1 << 25) | LoomView.buttonFeedbackFlags
        if text.theme.isDark { flags |= 1 }
        if userInterfaceLayoutDirection == .rightToLeft { flags |= 2 }
        if reducedMotion { flags |= 4 }
        var values: [LoomApp.Value] = [.double(bounds.width), .double(bounds.height), .double(CACurrentMediaTime()), .int(1),
                                       .double(text.scale), .int(flags), .null, .int((text.theme.identity &+ shaderGeneration) & Int.max)]
        if let style = LoomScrollIndicator.pageStyle(dark: text.theme.isDark) {
            values += [scrollInsets.map { .double($0.top) } ?? .null, scrollInsets.map { .double($0.bottom) } ?? .null,
                       .list([]), .null, .null, .null, style]
        } else if let scrollInsets { values += [.double(scrollInsets.top), .double(scrollInsets.bottom)] }
        return values
    }

    private func present(appearance: Bool = false) {
        guard let handle = session.handle, !bounds.isEmpty, page?.closed == false else { return }
        if let window, text.scale != window.backingScaleFactor {
            text.scale = window.backingScaleFactor
            renderer.scale = text.scale
        }
        if content.bounds.size != bounds.size {
            let previous = content.bounds.size
            for plane in [display.lowerRoot, content, display.upperRoot] { plane.bounds.size = bounds.size }
            onFrameSizeChange?(previous, bounds.size)
            session.publishViewSize(bounds.size)
        }
        let changed = session.hasPendingChanges || session.dirty
        session.deferFlushForRust()
        var theme = text.theme
        let applied = session.render(surface, [], theme: appearance ? (LoomRustSession.colors(theme), LoomWallpaperMode.packet((theme.wallpaper, theme.wallpaperPhase))) : nil, pins: pins?.prepare())
        guard applied, session.handle === handle else { session.onPagePresentation?(false); return }
        if let provider = theme.wallpaperProvider, session.document.uses(.gradient), handle.observe([.string("needsWallpaper")])?.firstFlag == true {
            let wallpaper = provider()
            (theme.wallpaper, theme.wallpaperPhase, theme.wallpaperProvider) = (wallpaper.mode, wallpaper.phase, nil)
            text.theme = theme
            renderer.theme = theme
            guard session.render(surface, [], theme: (LoomRustSession.colors(theme), LoomWallpaperMode.packet(wallpaper)), pins: pins?.prepare()), session.handle === handle else {
                session.onPagePresentation?(false)
                return
            }
        }
        let changedSlots = session.document.has(.media) ? slots.update(handle, [.int(Int(NodeKind.media.rawValue))], session.document, [:],
            follows: { _ in true }, remove: Self.releaseSlot) : false
        let shown = changedSlots != nil && display.present(page: handle.id, scale: text.scale) != .fallback
        if shown, !renderer.liveGlassGroups.isEmpty { renderer.placeGlassGroups() }
        if !shown { releaseSlots(); releaseShaders() }
        let mounted = shown && (changedSlots != true || mountSlots())
        if mounted { pins?.show(on: display) }
        if mounted { finishPresentedShaders() }
        session.onPagePresentation?(mounted)
        if mounted && changed && page?.closed == false { onUpdate?(LoomMetrics()) }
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

    private static func releaseSlot(_ element: Element) {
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
        control.mountHost.removeFromSuperview()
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
        return control.view
    }

    private func releaseSlots() {
        for slot in slots.mounts.values { Self.releaseSlot(slot.element) }
        slots = LoomPageSlots()
    }

    private func mountSlots() -> Bool {
        let now = CACurrentMediaTime()
        var hosted: [(rank: Int, view: LoomPlatformView)] = []
        for mount in slots.mounts.values {
            let element = mount.element
            guard page?.closed == false else { return false }
            if let artwork = element.renderObject as? LoomHostedLayer {
                if artwork.playsMedia { artwork.setPlayable(LoomHostedPlayback.shows(element, in: bounds) { $0.frame }) }
                continue
            }
            guard let media else { continue }
            let existing = element.renderObject as? LoomNativeControl
            guard let control = existing ?? media(element, { [weak self, weak element] value in
                guard let self, let element, element.renderObject != nil, let change = element.style.onChange else { return }
                session.perform(action: change, on: element, arguments: [value], directInput: true)
            }) else { continue }
            guard page?.closed == false else { return false }
            element.renderObject = control
            control.update(element, theme: text.theme, animated: false)
            guard page?.closed == false, element.renderObject === control else { return false }
            let child = control.view
            if child.superview !== self { addSubview(child) }
            hosted.append((mount.rank, child))
            let frame = control.frame(for: element.frame)
            if let framed = control as? LoomHostFramedControl { framed.slotChanged(frame) }
            else if child.frame != frame { child.frame = frame }
            if child.layer == nil { child.wantsLayer = true }
            guard let layer = child.layer else { continue }
            let anchor = layer.position
            let opacity = mount.level * Float(element.parent?.style.opacity ?? 1)
            LoomLayerTransaction.still {
                layer.opacity = opacity
                layer.transform = .init((mount.pose ?? .identity).hostedViewPose(anchor: anchor, isFlipped: isFlipped))
            }
            if layer.mask == nil, mount.tracks.contains(where: { $0.kind == 7 || $0.kind == 8 }) {
                let mask = CAShapeLayer()
                mask.frame = layer.bounds
                if mount.tracks.contains(where: { $0.kind == 7 }) { mask.backgroundColor = CGColor.black }
                layer.mask = mask
            }
            for track in mount.tracks {
                track.play(on: layer, mask: layer.mask, anchor: anchor, isFlipped: isFlipped, flips: child.isFlipped != isFlipped,
                           height: child.bounds.height, place: nil, frameTime: now, stepped: now)
            }
        }
        if let ordered = HostedPaintOrder.restacked(subviews, hosted: hosted) { subviews = ordered }
        return true
    }

    package override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(rect: .zero, options: [.activeInKeyWindow, .inVisibleRect, .mouseMoved, .mouseEnteredAndExited], owner: self)
        tracking = area
        addTrackingArea(area)
    }

    @discardableResult private func pointer(_ kind: Int, _ event: NSEvent, _ extra: [LoomApp.Value]) -> Bool {
        guard page?.closed == false else { return false }
        let p = convert(event.locationInWindow, from: nil)
        let input: [LoomApp.Value] = [.int(kind), .double(p.x), .double(p.y)] + extra
        guard let answer = session.pointer(input, window: event.locationInWindow, flags: event.modifierFlags.rawValue, time: CACurrentMediaTime()) else {
            page?.sourceFailed(PageFailure(.refused, .action))
            return true
        }
        if answer.flags & 1 != 0 {
            window?.makeFirstResponder(self)
            if answer.flags & 32 != 0 {
                send([.int(16), .null, .double(p.x), .double(p.y), .int(event.clickCount), .bool(event.modifierFlags.contains(.shift))])
            }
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
        guard reveal != nil, session.accept([.string("closeRows"), .double(CACurrentMediaTime()), .bool(animated && !reducedMotion), .bool(false)]) != nil else { return }
        noteReveal()
        needsLayout = true
    }
    package override func mouseDown(with event: NSEvent) { pointer(0, event, [.int(event.clickCount)]) }
    package override func rightMouseDown(with event: NSEvent) {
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
    package override func mouseUp(with event: NSEvent) { pointer(1, event, [.null, .bool(false)]) }
    package override func mouseDragged(with event: NSEvent) { pointer(6, event, [.double(LoomPressTravel.dragThreshold)]) }
    package override func mouseMoved(with event: NSEvent) { pointer(2, event, [.null, .bool(false)]) }
    package override func mouseEntered(with event: NSEvent) { mouseMoved(with: event) }
    package override func mouseExited(with event: NSEvent) {
        guard page?.closed == false else { return }
        if session.pointer([.int(2)], window: event.locationInWindow, flags: event.modifierFlags.rawValue, time: CACurrentMediaTime())?.changed == true { needsLayout = true }
    }
    package override func scrollWheel(with event: NSEvent) {
        if shouldScroll?(event) == false { return }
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
        return session.drop(LoomDropContents(info.draggingPasteboard), phase: phase, at: p)
    }
    package override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { draggingUpdated(sender) }
    package override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { drop(sender, "over") ? .copy : [] }
    package override func draggingExited(_ sender: NSDraggingInfo?) { if let sender { _ = drop(sender, "leave") } }
    package override func performDragOperation(_ sender: NSDraggingInfo) -> Bool { drop(sender, "land") }
}

extension LoomMacPageView: LoomPageView, NSTextInputClient, WindowTextEditor, NSUserInterfaceValidations {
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
        guard let id = firstEditor else { return nil }
        return isEditable || send([.int(16), .int(Int(truncatingIfNeeded: id)), .int(0)]) ? self : nil
    }
    package var focusedFieldId: String? { window?.firstResponder === self ? session.value(of: FocusPlan.focusedFieldSlot)?.asString.flatMap { $0.isEmpty ? nil : $0 } : nil }
    package func focusField(id: String, selectAll: Bool) -> Bool {
        guard !id.isEmpty, let window, send([.int(16), .string(id), .int(selectAll ? 1 : 0)]) else { return false }
        return window.makeFirstResponder(self)
    }

    @discardableResult func send(_ event: [LoomApp.Value], editor: LoomApp.Value? = nil) -> Bool {
        guard page?.closed == false, var reply = session.input(event, surface: surface, editor: editor),
              let flags = reply.byte() else { return false }
        needsLayout = true
        return flags & 1 != 0
    }

    private var editing: (id: LoomApp.Value, body: LoomRustReader)? {
        guard page?.closed == false, let handle = session.handle, var reply = handle.observe([.string("editing")]),
              let lease = reply.integer(8), let size = reply.count(), size > 48, let field = reply.integer(8) else { return nil }
        return (.list([handle.id, field, lease].map { .int(Int(truncatingIfNeeded: $0)) }), reply)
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
        return true
    }

    package override func keyDown(with event: NSEvent) {
        if let edit = editing {
            if !hasMarkedText() {
                let letter = event.charactersIgnoringModifiers.map(LoomApp.Value.string) ?? .null
                if send([.int(11), .int(Int(event.keyCode)), letter, .int(Int(event.eventModifiers.rawValue))], editor: edit.id) { return }
            }
            interpretKeyEvents([event])
        } else if sceneKey(event) {
            return
        } else if event.keyCode == 48 {
            send([.int(5), .bool(!event.modifierFlags.contains(.shift))])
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
        case "insertTab:", "insertBacktab:": return send([.int(5), .bool(name == "insertTab:")])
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
    @objc func paste(_ sender: Any?) { command(#selector(paste(_:))) }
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
