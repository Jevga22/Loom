import AppKit
import CLoomBridge
import CLoomMacDisplay
import LoomApp
import LoomBridge
import LoomCore
import LoomCoreAnimationCA

final class LoomMacPageView: NSView, LoomRuntimeDelegate {
    private weak var page: Page?
    let session: LoomRustSession
    var windowAttachment: UInt64 = 0
    var onUpdate: ((LoomMetrics) -> Void)?, onWindowChange: ((LoomWindowChange) -> Void)?
    private let text: TextSystem
    private let content = CALayer()
    private let display: LoomMacDisplay
    private let media: LoomNativeControlFactory?
    private var slots = LoomPageSlots()
    private var tracking: NSTrackingArea?
    private var reducedMotion = false
    private var composition: LoomApp.Value?

    init(page: Page, document: Document, context: LoomUIContext, values: [String: LoomApp.Value], frame: CGRect, images: LoomImageSource?,
         media: LoomNativeControlFactory? = nil, mediaMeasure: LoomNativeControlMeasure? = nil, layers: LoomHostedLayerFactory? = nil) {
        self.page = page
        self.media = document.has(.media) ? media ?? context.makeNativeControl : nil
        let environment = ContextEnvironment(context)
        text = TextSystem(theme: context.theme)
        text.measureMedia = mediaMeasure
        text.measureNativeControl = context.measureNativeControl
        environment.textSystem = text
        session = LoomRustSession(document: document, environment: environment, initialState: values,
                                  lazy: context.virtualizesLists, libraries: context.libraries, trust: .app,
                                  maximumElements: context.maximumElements, profiler: context.profiler,
                                  spanTextLayout: environment, text: text, pageRules: context.pageRules, mode: .direct)
        display = LoomMacDisplay(root: content, enabled: true)
        display.providesTextFields = context.makeNativeControl != nil && context.nativeControls.contains(.textField)
        super.init(frame: frame)
        wantsLayer = true
        layerContentsRedrawPolicy = .never
        for plane in [display.lowerRoot, content, display.upperRoot] {
            plane.prepareLoomContent()
            layer?.addSublayer(plane)
        }
        session.delegate = self
        session.onPageRetired = { [weak self, weak page] in
            self?.display.frameView = nil
            self?.releaseSlots()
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
        display.resourceLayer = { [weak self] resource, identity, instance, name, frame, checkmark in
            guard let self else { return nil }
            if resource == .text || checkmark {
                var unused: UInt8 = 0
                guard let page = session.handle, let bytes = try? loom_page_element_into(page.id, instance, &unused, 0).bytes() else { return nil }
                var reader = LoomRustReader(bytes)
                if checkmark {
                    var style = Style()
                    guard let leaf = reader.readLeaf(into: &style) else { return nil }
                    return ImageLayer.checkboxPaint(style, leaf.font, leaf.foreground, frame.size, text.theme, text.scale)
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
                if let hosted = previous ?? (name.hasPrefix("frames:") ? LoomFramesLayer() : layers?(element)) {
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
            if let images, images.handles(name) {
                let request = images.loadImage(name, size: frame.size, scale: text.scale) { [weak layer] image, _ in
                    layer?.contents = image
                    if image == nil { layer?.setValue(nil, forKey: "loomMediaRequest") }
                }
                layer.setValue(request, forKey: "loomMediaRequest")
            } else if resource == .picture, ImageLayer.isSymbolName(name), let page = session.handle {
                var unused: UInt8 = 0
                guard let bytes = try? loom_page_element_into(page.id, instance, &unused, 0).bytes() else { return layer }
                var reader = LoomRustReader(bytes), style = Style()
                guard let leaf = reader.readLeaf(into: &style) else { return layer }
                let theme = text.theme
                let fallback = LoomSymbolStyle.fallback(style.leafImage.symbol, name: name)
                layer.contentsGravity = ImageLayer.gravity(style.leafImage.mode)
                layer.contents = ImageLayer.resolvePlain(style, font: leaf.font, foreground: leaf.foreground, name: fallback ?? name,
                    symbolFallback: fallback, size: frame.size, scale: text.scale, theme: theme, space: nil, tint: ImageLayer.ownTint(style, theme: theme))?.image
            } else {
                layer.contents = text.theme.images?(name)
            }
            return layer
        }
        if session.dropTargets { registerForDraggedTypes(LoomDropContents.types) }
    }

    required init?(coder: NSCoder) { nil }
    deinit { display.frameView = nil; releaseSlots() }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    var loomCallOrigin: AnyObject { self }
    func loomRuntime(_ runtime: LoomRustSession, emitted name: String, args: [LoomApp.Value]) { page?.emit(name, args) }
    func loomRuntimeNeedsFlush(_ runtime: LoomRustSession) { needsLayout = true }
    func loomRuntimeWillScheduleActions(_ runtime: LoomRustSession) {}

    func apply(_ environment: LoomApp.Environment, context: LoomUIContext?) {
        userInterfaceLayoutDirection = environment.direction == .rightToLeft ? .rightToLeft : .leftToRight
        reducedMotion = environment.reducedMotion
        if let context {
            text.theme = context.theme
            (session.environment as? ContextEnvironment)?.refresh(context)
            session.refreshEnvironment()
        }
        session.set(LoomDisplaySettings.motionSlot, .bool(reducedMotion))
        let background = session.document.meta["background"]?.asString ?? "background"
        display.backgroundColor = text.theme.colorOrNil(.token(background))
        present(appearance: true)
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        display.frameView = window == nil || isHiddenOrHasHiddenAncestor ? nil : self
        if window != nil { needsLayout = true }
        windowAttachment &+= 1; onWindowChange?(.attachment(window))
    }

    override func viewDidHide() { super.viewDidHide(); display.frameView = nil }
    override func viewDidUnhide() { super.viewDidUnhide(); display.frameView = self; needsLayout = true }
    override func viewDidChangeBackingProperties() { super.viewDidChangeBackingProperties(); needsLayout = true; if let window { onWindowChange?(.backingProperties(window)) } }
    override func layout() { super.layout(); present() }

    func reveal(id: String, animated: Bool, flash: Bool) -> Bool {
        guard !id.isEmpty, page?.closed == false, let handle = session.handle else { return false }
        let name = Array(id.utf8)
        guard loom_scroll_enqueue(handle.id, name, name.count, 4, [], 0, text.scale, animated && !reducedMotion, true).taken else { return false }
        present()
        guard session.handle === handle, let frame = pageRect(id: id, skipHidden: true) else { return false }
        if flash { _ = LoomRevealMotion.flash(frame: frame, color: LoomRevealRuntimePlan.lightColor(text.theme), delay: 0, in: content) }
        return true
    }

    private var scrollInsets: (top: CGFloat, bottom: CGFloat)?
    func setScrollInsets(top: CGFloat, bottom: CGFloat) { scrollInsets = (top, bottom); needsLayout = true }

    private var surface: [LoomApp.Value] {
        var flags = 16 | 16777216 | (1 << 25) | LoomView.buttonFeedbackFlags
        if text.theme.isDark { flags |= 1 }
        if userInterfaceLayoutDirection == .rightToLeft { flags |= 2 }
        if reducedMotion { flags |= 4 }
        var values: [LoomApp.Value] = [.double(bounds.width), .double(bounds.height), .double(CACurrentMediaTime()), .int(1),
                                       .double(text.scale), .int(flags), .null, .int(text.theme.identity & Int.max)]
        if let scrollInsets { values += [.double(scrollInsets.top), .double(scrollInsets.bottom)] }
        return values
    }

    private func present(appearance: Bool = false) {
        guard let handle = session.handle, !bounds.isEmpty, page?.closed == false else { return }
        text.scale = window?.backingScaleFactor ?? text.scale
        if content.bounds.size != bounds.size {
            for plane in [display.lowerRoot, content, display.upperRoot] { plane.bounds.size = bounds.size }
            session.publishViewSize(bounds.size)
        }
        let changed = session.hasPendingChanges
        session.deferFlushForRust()
        var theme = text.theme
        let applied = session.render(surface, [], theme: appearance ? (LoomRustSession.colors(theme), LoomWallpaperMode.packet((theme.wallpaper, theme.wallpaperPhase))) : nil)
        guard applied, session.handle === handle else { session.onPagePresentation?(false); return }
        if let provider = theme.wallpaperProvider, session.document.uses(.gradient), handle.observe([.string("needsWallpaper")])?.firstFlag == true {
            let wallpaper = provider()
            (theme.wallpaper, theme.wallpaperPhase, theme.wallpaperProvider) = (wallpaper.mode, wallpaper.phase, nil)
            text.theme = theme
            guard session.render(surface, [], theme: (LoomRustSession.colors(theme), LoomWallpaperMode.packet(wallpaper))), session.handle === handle else {
                session.onPagePresentation?(false)
                return
            }
        }
        let changedSlots = session.document.has(.media) ? slots.update(handle, [.int(Int(NodeKind.media.rawValue))], session.document, [:],
            follows: { _ in true }, remove: Self.releaseSlot) : false
        let shown = changedSlots != nil && display.present(page: handle.id, scale: text.scale) != .fallback
        if !shown { releaseSlots() }
        let mounted = shown && (changedSlots != true || mountSlots())
        session.onPagePresentation?(mounted)
        if mounted && changed && page?.closed == false { onUpdate?(LoomMetrics()) }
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

    override func updateTrackingAreas() {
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
        LoomHostCursor.named(answer.cursor)?.set()
        if answer.changed { needsLayout = true }
        return answer.flags & 4 != 0
    }

    override func mouseDown(with event: NSEvent) { pointer(0, event, [.int(event.clickCount)]) }
    override func rightMouseDown(with event: NSEvent) {
        if !pointer(15, event, []) { super.rightMouseDown(with: event) }
    }
    override func menu(for event: NSEvent) -> NSMenu? {
        guard var reply = session.handle?.observe([.string("selectionMenu")]), let count = reply.count(), count > 0 else { return nil }
        let menu = NSMenu()
        for index in 0..<count {
            guard let group = reply.byte(), let label = reply.text(), let action = reply.text() else { return nil }
            if index > 0 && group != 0 { menu.addItem(.separator()) }
            menu.addItem(withTitle: label, action: NSSelectorFromString(action), keyEquivalent: "").target = self
        }
        return menu
    }
    override func mouseUp(with event: NSEvent) { pointer(1, event, [.null, .bool(false)]) }
    override func mouseDragged(with event: NSEvent) { pointer(6, event, [.double(LoomPressTravel.dragThreshold)]) }
    override func mouseMoved(with event: NSEvent) { pointer(2, event, [.null, .bool(false)]) }
    override func mouseEntered(with event: NSEvent) { mouseMoved(with: event) }
    override func mouseExited(with event: NSEvent) {
        guard page?.closed == false else { return }
        if session.pointer([.int(2)], window: event.locationInWindow, flags: event.modifierFlags.rawValue, time: CACurrentMediaTime())?.changed == true { needsLayout = true }
    }
    override func scrollWheel(with event: NSEvent) {
        if !pointer(3, event, [.double(event.scrollingDeltaX), .double(event.scrollingDeltaY),
                               .int(Int(event.eventPhase.rawValue)), .int(Int(event.eventMomentum.rawValue)),
                               .bool(event.hasPreciseScrollingDeltas), .int(Int(event.eventModifiers.rawValue)),
                               .bool(event.isDirectionInvertedFromDevice)]) { super.scrollWheel(with: event) }
    }
    override func magnify(with event: NSEvent) {
        if !pointer(16, event, [.bool(false), .int(Int(event.eventPhase.rawValue)), .double(event.magnification)]) { super.magnify(with: event) }
    }
    override func rotate(with event: NSEvent) {
        if !pointer(16, event, [.bool(true), .int(Int(event.eventPhase.rawValue)), .double(Double(event.rotation))]) { super.rotate(with: event) }
    }
    private func drop(_ info: NSDraggingInfo, _ phase: String) -> Bool {
        guard page?.closed == false else { return false }
        let p = convert(info.draggingLocation, from: nil)
        return session.drop(LoomDropContents(info.draggingPasteboard), phase: phase, at: p)
    }
    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { draggingUpdated(sender) }
    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { drop(sender, "over") ? .copy : [] }
    override func draggingExited(_ sender: NSDraggingInfo?) { if let sender { _ = drop(sender, "leave") } }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool { drop(sender, "land") }
}

extension LoomMacPageView: LoomPageView, NSTextInputClient, WindowTextEditor, NSUserInterfaceValidations {
    var isEditable: Bool { editing != nil }
    private var firstEditor: UInt64? {
        guard page?.closed == false, NodeKind.pageEditors.contains(where: session.document.has),
              var reply = session.handle?.observe([.string("firstEditor")]) else { return nil }
        return reply.integer(8)
    }
    var hasTextInput: Bool { firstEditor != nil }
    func firstTextInputResponder() -> LoomPlatformResponder? {
        guard let id = firstEditor else { return nil }
        return isEditable || send([.int(16), .int(Int(truncatingIfNeeded: id)), .int(0)]) ? self : nil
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

    override func keyDown(with event: NSEvent) {
        if let edit = editing {
            if !hasMarkedText() {
                let letter = event.charactersIgnoringModifiers.map(LoomApp.Value.string) ?? .null
                if send([.int(11), .int(Int(event.keyCode)), letter, .int(Int(event.eventModifiers.rawValue))], editor: edit.id) { return }
            }
            interpretKeyEvents([event])
        } else if event.keyCode == 48 {
            send([.int(5), .bool(!event.modifierFlags.contains(.shift))])
        } else if let name = LoomView.shortcutKeyName(event), send([.int(4), .string(name), .bool(event.isARepeat)]) {
            return
        } else { super.keyDown(with: event) }
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard window?.firstResponder === self, event.modifierFlags.contains(.command), let edit = editing else {
            return super.performKeyEquivalent(with: event)
        }
        let letter = event.charactersIgnoringModifiers.map(LoomApp.Value.string) ?? .null
        if send([.int(11), .int(Int(event.keyCode)), letter, .int(Int(event.eventModifiers.rawValue))], editor: edit.id) { return true }
        return super.performKeyEquivalent(with: event)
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

    override func doCommand(by selector: Selector) {
        if !command(selector) { super.doCommand(by: selector) }
    }
    override func tryToPerform(_ action: Selector, with object: Any?) -> Bool {
        command(action) || super.tryToPerform(action, with: object)
    }
    func validateUserInterfaceItem(_ item: NSValidatedUserInterfaceItem) -> Bool {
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
    override func selectAll(_ sender: Any?) { command(#selector(selectAll(_:))) }

    private func edit(_ raw: Any, _ range: NSRange, marking selected: NSRange? = nil) {
        defer { if selected == nil { composition = nil } }
        guard let text = raw as? String ?? (raw as? NSAttributedString)?.string, let id = editing?.id,
              composition == nil || composition == id else { composition = nil; return }
        var input: [LoomApp.Value] = [.int(selected == nil ? 12 : 14), .string(text)]
        if let range = Range(range) { input += [.int(range.lowerBound), .int(range.upperBound)] }
        if let selected, let span = Range(selected) { input += [.int(span.lowerBound), .int(span.upperBound)] }
        if send(input, editor: id), selected != nil { composition = id }
    }
    func insertText(_ string: Any, replacementRange: NSRange) { edit(string, replacementRange) }
    func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) { edit(string, replacementRange, marking: selectedRange) }
    func unmarkText() {
        if let composition { send([.int(15)], editor: composition) }
        composition = nil
    }
    func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }
    private var ranges: (selected: NSRange, marked: NSRange)? {
        guard var reply = editing?.body, reply.text() != nil, reply.count() != nil,
              let anchor = reply.count(), let caret = reply.count(), let from = reply.count(), let to = reply.count(), to >= from else { return nil }
        return (NSRange(location: min(anchor, caret), length: abs(caret - anchor)),
                NSRange(location: from == UInt32.max ? NSNotFound : from, length: to - from))
    }
    func hasMarkedText() -> Bool { markedRange().location != NSNotFound }
    func markedRange() -> NSRange { ranges?.marked ?? NSRange(location: NSNotFound, length: 0) }
    func selectedRange() -> NSRange { ranges?.selected ?? NSRange(location: NSNotFound, length: 0) }
    func attributedSubstring(forProposedRange range: NSRange, actualRange: NSRangePointer?) -> NSAttributedString? {
        guard let id = editing?.id, let span = Range(range),
              var reply = session.handle?.observe([.string("editing"), id, .string("substring"), .int(span.lowerBound), .int(span.upperBound)]),
              let location = reply.count(), let length = reply.count(), let text = reply.text() else { return nil }
        actualRange?.pointee = NSRange(location: location, length: length)
        return NSAttributedString(string: text)
    }
    func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        guard let window, let span = Range(range), let id = editing?.id, let handle = session.handle else { return .zero }
        var reply = handle.observe([.string("editing"), id, .int(span.lowerBound), .int(span.upperBound)])
        if reply == nil { reply = handle.observe([.string("editing"), id, .string("bounds")]) }
        guard let box = reply?.rect() else { return .zero }
        if let start = reply?.count(), let length = reply?.count() {
            actualRange?.pointee = NSRange(location: start, length: length)
        } else { actualRange?.pointee = range }
        return window.convertToScreen(convert(box, to: nil))
    }
    func characterIndex(for screenPoint: NSPoint) -> Int {
        guard let window, let id = editing?.id else { return NSNotFound }
        let p = convert(window.convertPoint(fromScreen: screenPoint), from: nil)
        var reply = session.handle?.observe([.string("editing"), id, .double(p.x), .double(p.y), .null])
        return reply?.count() ?? NSNotFound
    }
}
