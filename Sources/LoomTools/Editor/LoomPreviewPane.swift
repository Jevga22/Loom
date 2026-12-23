import AppKit
import LoomCore
@_spi(LoomTools) import LoomUI

public protocol LoomConsentSubject: AnyObject {
    var configuration: LoomEditorConfiguration { get }
    var window: NSWindow? { get }
}

extension LoomEditorView: LoomConsentSubject {}

public struct LoomPreviewStateSlot: Equatable {
    public let name: String
    public let value: String
}

public struct LoomPreviewEvent: Equatable {
    public let time: Date
    public let name: String
    public let arguments: String
}

public struct LoomPreviewTreeRow: Equatable {
    public let index: Int
    public let depth: Int
    public let kind: String
    public let identifier: String
    public let frame: CGRect
    public let layers: Int
    public let flags: String
}

public final class LoomPreviewPane: NSView, LoomConsentSubject {
    public private(set) var configuration: LoomEditorConfiguration
    public private(set) var preview: LoomView?
    public private(set) var error: String?
    public private(set) var blocked: (title: String, detail: String)?
    public private(set) var events: [LoomPreviewEvent] = []
    public var onChange: (() -> Void)?
    public var maxEvents = 200
    public var maxTreeRows = 400

    private let canvas = PreviewCanvas()
    private var compilation: EditorCompilation?
    private var blockedCompilation: EditorCompilation?
    private var revision = 0
    private var pendingCompile: DispatchWorkItem?
    private var pendingNotify = false
    private static let compileQueue = DispatchQueue(label: "LoomPreviewPane.compile", qos: .userInitiated)
    private lazy var consentGate: LoomChromeHostView = {
        let host = LoomChromeHostView(source: EditorChromeDocuments.consentGate, frame: bounds)
        host.autoresizingMask = [.width, .height]
        host.onEmit = { [weak self] name, _ in
            if name == "review" { self?.reviewConsent() }
        }
        return host
    }()

    public init(configuration: LoomEditorConfiguration, frame: NSRect = NSRect(x: 0, y: 0, width: 480, height: 600)) {
        self.configuration = configuration
        super.init(frame: frame)
        wantsLayer = true
        layer?.masksToBounds = true
        canvas.frame = bounds
        canvas.autoresizingMask = [.width, .height]
        canvas.deviceTitle = configuration.title
        addSubview(canvas)
        LoomPreviewPane.livePanes.add(self)
    }

    required init?(coder: NSCoder) { fatalError() }

    static let livePanes = NSHashTable<LoomPreviewPane>.weakObjects()

    public override var isFlipped: Bool { true }

    public var source: String { compilation?.source ?? blockedCompilation?.source ?? configuration.source }

    public func configure(_ configuration: LoomEditorConfiguration) {
        release()
        self.configuration = configuration
        canvas.deviceTitle = configuration.title
        events = []
        update(source: configuration.source, immediately: true)
    }

    public func update(source text: String, immediately: Bool = false) {
        pendingCompile?.cancel()
        revision += 1
        let ticket = revision
        let config = configuration
        let compile = {
            Result {
                if let isolated = config.isolatedCompiler { return try EditorCompilation(text, compile: isolated) }
                return try EditorCompilation(text, prelude: config.prelude, libraries: config.context.libraries, trust: config.trust, modules: config.moduleResolver, sourceID: config.sourceID)
            }
        }
        let work = DispatchWorkItem {
            let done = DispatchSemaphore(value: 0)
            let thread = Thread {
                defer { done.signal() }
                let result = autoreleasepool(invoking: compile)
                DispatchQueue.main.async { [weak self] in
                    guard let self, self.revision == ticket else { return }
                    self.pendingCompile = nil
                    self.apply(result)
                }
            }
            thread.stackSize = 64 * 1024 * 1024
            thread.qualityOfService = .userInitiated
            thread.start()
            done.wait()
        }
        pendingCompile = work
        if immediately {
            Self.compileQueue.async(execute: work)
        } else {
            Self.compileQueue.asyncAfter(deadline: .now() + 0.12, execute: work)
        }
    }

    func apply(_ result: Result<EditorCompilation, Error>) {
        do {
            let compiled = try result.get()
            if configuration.validatesBeforePreview, let problem = configuration.validate?(compiled.document) {
                throw LoomCompilation.Failure(message: problem)
            }
            if case let .blocked(title, detail) = LoomEditorView.consent?.check(self, compiled.document, compiled.source) ?? .allowed {
                block(compiled, title: title, detail: detail)
                return
            }
            unblock()
            show(compiled.document)
            compilation = compiled
            error = configuration.validatesBeforePreview ? nil : configuration.validate?(compiled.document)
        } catch {
            self.error = (error as? LoomCompilation.Failure).map { $0.line > 0 ? "\($0.line):\($0.column): \($0.message)" : $0.message } ?? "\(error)"
        }
        notify(now: true)
    }

    private func show(_ document: Document) {
        if let preview {
            configuration.documentScope?.detach(preview.runtime)
            preview.update(context: configuration.context, document: document)
            _ = configuration.documentScope?.attach(preview.runtime)
            return
        }
        let view = LoomView(document: document, context: configuration.context, initialState: configuration.initialState, frame: canvas.bounds,
                            images: configuration.images, media: configuration.media, trust: configuration.trust, startsSources: true, rendersInitially: false)
        view.routesKeys = true
        view.onEmit = { [weak self] name, args in self?.record(name, args) }
        view.onUpdate = { [weak self] _ in self?.notify(now: false) }
        _ = configuration.documentScope?.attach(view.runtime)
        canvas.preview = view
        preview = view
        canvas.layoutSubtreeIfNeeded()
        view.updateNow()
    }

    private func block(_ compiled: EditorCompilation, title: String, detail: String) {
        blockedCompilation = compiled
        blocked = (title, detail)
        stopPreview()
        consentGate.frame = bounds
        consentGate.set("title", .string(title))
        consentGate.set("detail", .string(detail))
        consentGate.flush()
        if consentGate.superview !== self { addSubview(consentGate) }
        error = nil
        notify(now: true)
    }

    private func unblock() {
        blockedCompilation = nil
        blocked = nil
        if consentGate.superview != nil { consentGate.removeFromSuperview() }
    }

    public func reviewConsent() {
        guard let pending = blockedCompilation, let consent = LoomEditorView.consent else { return }
        consent.review(self, pending.document, pending.source) { [weak self] in
            guard let self else { return }
            if self.blockedCompilation?.source == pending.source {
                self.unblock()
                self.show(pending.document)
                self.compilation = pending
                self.notify(now: true)
            } else {
                self.update(source: self.source, immediately: true)
            }
        }
    }

    func recheckConsent() {
        if let pending = blockedCompilation ?? compilation { apply(.success(pending)) }
    }

    private func record(_ name: String, _ args: [Value]) {
        let redactor = preview?.runtime.redactor()
        events.append(LoomPreviewEvent(time: Date(), name: name, arguments: args.map { (redactor?.value($0) ?? $0).literal }.joined(separator: ", ")))
        if events.count > maxEvents { events.removeFirst(events.count - maxEvents) }
        notify(now: false)
    }

    public func clearEvents() {
        events = []
        notify(now: true)
    }

    private func notify(now: Bool) {
        if now {
            onChange?()
            return
        }
        guard !pendingNotify else { return }
        pendingNotify = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self] in
            guard let self else { return }
            self.pendingNotify = false
            self.onChange?()
        }
    }

    public var stateSlots: [LoomPreviewStateSlot] {
        guard let preview, let compilation else { return [] }
        let redactor = preview.runtime.redactor()
        return compilation.document.state.map { slot in
            LoomPreviewStateSlot(name: slot.name, value: redactor.value(preview.runtime.value(of: slot.name) ?? .null).literal)
        }
    }

    public func setState(_ name: String, literal: String) throws {
        guard let preview, compilation?.document.state.contains(where: { $0.name == name }) == true else { return }
        guard let value = try EditorCompilation.stateValue(literal, trust: configuration.trust) else { return }
        preview.runtime.set(name, value)
        preview.updateNow()
        notify(now: true)
    }

    public var treeRows: [LoomPreviewTreeRow] {
        guard let preview, let root = preview.runtime.root else { return [] }
        return EditorTreeModel.rows(root: root, limit: maxTreeRows) { element, index, depth in
            LoomPreviewTreeRow(index: index, depth: depth, kind: "\(element.kind)", identifier: element.style.id,
                               frame: preview.renderedFrame(element), layers: EditorTree.layerCount(element),
                               flags: EditorTreeModel.flags(element))
        }
    }

    private func stopPreview() {
        if let preview {
            configuration.documentScope?.detach(preview.runtime)
            preview.runtime.stopSources()
            preview.runtime.cancelScheduledActions()
            preview.cancelPendingAwaits()
            preview.onEmit = nil
            preview.onUpdate = nil
        }
        canvas.preview = nil
        preview = nil
        compilation = nil
    }

    public func release() {
        pendingCompile?.cancel()
        pendingCompile = nil
        revision += 1
        unblock()
        stopPreview()
        error = nil
    }
}

extension LoomEditorView {
    static func recheckPreviewPanes() {
        for pane in LoomPreviewPane.livePanes.allObjects { pane.recheckConsent() }
    }
}

final class EditorTree: NSObject, NSOutlineViewDataSource, NSOutlineViewDelegate, NSTabViewDelegate {
    let scroll = NSScrollView()
    let outline = NSOutlineView()
    weak var preview: LoomView? {
        didSet { if preview !== oldValue { selected = nil; reload() } }
    }
    var onSelect: ((Element?) -> Void)?
    private(set) var selected: Element?
    private var model = EditorTreeModel()
    private var visible = false
    private var pending = false
    private var revealing = false

    override init() {
        super.init()
        let columns: [(String, String, CGFloat)] = [("element", "Element", 240), ("frame", "Frame", 160), ("layers", "Layers", 58), ("flags", "Flags", 110)]
        for (id, title, width) in columns {
            let c = NSTableColumn(identifier: .init(id))
            c.title = title
            c.width = width
            outline.addTableColumn(c)
            if id == "element" { outline.outlineTableColumn = c }
        }
        outline.dataSource = self
        outline.delegate = self
        outline.rowHeight = 22
        outline.usesAlternatingRowBackgroundColors = false
        outline.autoresizesOutlineColumn = false
        outline.indentationPerLevel = 14
        if #available(macOS 11.0, *) { outline.style = .plain }
        outline.setAccessibilityLabel("Element tree")
        outline.setAccessibilityIdentifier("editor.tree")
        scroll.documentView = outline
        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = true
        scroll.autohidesScrollers = true
        scroll.borderType = .noBorder
    }

    func setVisible(_ isVisible: Bool) {
        visible = isVisible
        if visible { reload() }
    }

    func tabView(_ tabView: NSTabView, didSelect tabViewItem: NSTabViewItem?) {
        visible = (tabViewItem?.identifier as? String) == "tree"
        if visible { reload() }
    }

    func setNeedsReload() {
        guard visible, !pending else { return }
        pending = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self] in
            guard let self = self else { return }
            self.pending = false
            self.reload()
        }
    }

    func reload() {
        guard visible else { return }
        let keep = selected
        let runtime = preview?.runtime
        switch model.reload(root: runtime?.root, generation: runtime?.hierarchyGeneration,
                            hasOffscreenRows: outline.numberOfRows > outline.rows(in: outline.visibleRect).length) {
        case .cells:
            let rows = IndexSet(integersIn: 0..<outline.numberOfRows)
            let columns = IndexSet(integersIn: 0..<outline.numberOfColumns)
            outline.reloadData(forRowIndexes: rows, columnIndexes: columns)
        case .hierarchy:
            outline.reloadData()
            if let root = model.initialExpansion(for: runtime?.root) {
                outline.expandItem(root)
                for child in root.children { outline.expandItem(child) }
            }
        }
        if let keep = EditorTreeModel.retainedSelection(keep, root: preview?.runtime.root) {
            reveal(keep)
        } else {
            selected = nil
        }
    }

    func reveal(_ e: Element) {
        for ancestor in EditorTreeModel.ancestors(of: e) { outline.expandItem(ancestor) }
        let row = outline.row(forItem: e)
        selected = e
        guard row >= 0 else { return }
        revealing = true
        outline.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false)
        outline.scrollRowToVisible(row)
        revealing = false
    }

    var rows: [String] {
        (0..<outline.numberOfRows).compactMap { row in (outline.item(atRow: row) as? Element).map { String(repeating: "  ", count: outline.level(forRow: row)) + label($0) } }
    }

    func outlineView(_ outlineView: NSOutlineView, numberOfChildrenOfItem item: Any?) -> Int {
        if let e = item as? Element { return e.children.count }
        return preview == nil ? 0 : 1
    }

    func outlineView(_ outlineView: NSOutlineView, child index: Int, ofItem item: Any?) -> Any {
        guard let e = item as? Element else { return preview!.runtime.root! }
        return e.children[index]
    }

    func outlineView(_ outlineView: NSOutlineView, isItemExpandable item: Any) -> Bool {
        (item as? Element).map { !$0.children.isEmpty } ?? false
    }

    func label(_ e: Element) -> String { EditorTreeModel.label(e) }

    static func layerCount(_ layer: CALayer) -> Int {
        1 + (layer.sublayers ?? []).reduce(0) { $0 + layerCount($1) }
    }

    static func layerCount(_ e: Element) -> Int {
        if let layer = e.renderObject as? CALayer { return layerCount(layer) }
        return e.children.reduce(0) { $0 + layerCount($1) }
    }

    func flags(_ e: Element) -> String { EditorTreeModel.flags(e) }

    func outlineView(_ outlineView: NSOutlineView, viewFor tableColumn: NSTableColumn?, item: Any) -> NSView? {
        guard let e = item as? Element else { return nil }
        let text: String
        switch tableColumn?.identifier.rawValue {
        case "frame":
            let f = preview?.renderedFrame(e) ?? e.frame
            text = String(format: "%.0f, %.0f  %.0f×%.0f", f.minX, f.minY, f.width, f.height)
        case "layers":
            text = "\(EditorTree.layerCount(e))"
        case "flags":
            text = flags(e)
        default:
            text = label(e)
        }
        let identifier = tableColumn?.identifier ?? NSUserInterfaceItemIdentifier("element")
        let field: NSTextField
        if let reused = outlineView.makeView(withIdentifier: identifier, owner: self) as? NSTextField {
            field = reused
        } else {
            field = NSTextField(labelWithString: "")
            field.identifier = identifier
            field.font = (LoomFont.loomMonospaced(ofSize: 11, weight: identifier.rawValue == "element" ? .medium : .regular) as NSFont)
            field.lineBreakMode = .byTruncatingTail
        }
        field.stringValue = text
        field.textColor = identifier.rawValue == "flags" || e.style.hidden || !e.rendered ? .secondaryLabelColor : .labelColor
        return field
    }

    func outlineViewSelectionDidChange(_ notification: Notification) {
        guard !revealing else { return }
        let row = outline.selectedRow
        selected = row >= 0 ? outline.item(atRow: row) as? Element : nil
        onSelect?(selected)
    }
}

final class PreviewCanvas: NSView {
    var performanceLabel: NSTextField? {
        didSet {
            if let performanceLabel {
                performanceLabel.wantsLayer = true
                performanceLabel.layer?.cornerRadius = 6
                performanceLabel.layer?.masksToBounds = true
                addSubview(performanceLabel)
            }
        }
    }

    private let stageContainer = FlippedStageView()
    private let chromeHeader = PreviewDeviceChromeView()
    private let zoomLayerHost = FlippedStageView()
    private let hudLabel = NSTextField(labelWithString: "")

    var preview: LoomView? {
        didSet {
            oldValue?.removeFromSuperview()
            if let p = preview {
                zoomLayerHost.addSubview(p, positioned: .below, relativeTo: overlay)
            }
            needsLayout = true
        }
    }

    var overlay: InspectOverlay? {
        didSet {
            oldValue?.removeFromSuperview()
            if let o = overlay {
                zoomLayerHost.addSubview(o)
            }
            needsLayout = true
        }
    }

    var previewWidth: CGFloat? {
        didSet {
            if let next = PreviewStageLayout.preset(forWidth: previewWidth, current: preset) { preset = next }
            needsLayout = true
        }
    }

    var preset: LoomPreviewDevicePreset = .fit {
        didSet {
            needsLayout = true
            needsDisplay = true
        }
    }

    var zoom: CGFloat = 1.0 {
        didSet {
            zoom = PreviewStageLayout.zoom(zoom)
            needsLayout = true
        }
    }

    var deviceTitle: String = "Preview" {
        didSet {
            chromeHeader.titleText = deviceTitle
        }
    }

    override var isFlipped: Bool { true }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        stageContainer.wantsLayer = true
        zoomLayerHost.wantsLayer = true
        addSubview(stageContainer)
        stageContainer.addSubview(chromeHeader)
        stageContainer.addSubview(zoomLayerHost)

        hudLabel.font = (LoomFont.loomMonospaced(ofSize: 10.5, weight: .semibold) as NSFont)
        hudLabel.textColor = .white
        hudLabel.drawsBackground = true
        hudLabel.backgroundColor = NSColor(srgbRed: 0.11, green: 0.13, blue: 0.17, alpha: 0.92)
        hudLabel.wantsLayer = true
        hudLabel.layer?.cornerRadius = 5
        hudLabel.layer?.masksToBounds = true
        hudLabel.isHidden = true
        addSubview(hudLabel)
    }

    required init?(coder: NSCoder) { fatalError() }

    private var isDark: Bool { effectiveAppearance.loomIsDark }

    func showInspectorHUD(_ text: String?, targetRectInPreview: CGRect?) {
        guard let text, !text.isEmpty, let targetRectInPreview, let preview else {
            hudLabel.isHidden = true
            return
        }
        hudLabel.stringValue = "  \(text)  "
        hudLabel.sizeToFit()
        let converted = preview.convert(targetRectInPreview, to: self)
        hudLabel.frame = PreviewStageLayout.inspectorLabel(size: hudLabel.frame.size, target: converted, in: bounds.size)
        hudLabel.isHidden = false
    }

    override func layout() {
        super.layout()
        let dark = isDark
        let style = preset.frameStyle
        let layout = PreviewStageLayout(bounds: bounds.size, preset: preset, previewWidth: previewWidth, zoom: zoom)

        stageContainer.frame = layout.stage
        chromeHeader.isHidden = layout.header.height == 0
        chromeHeader.style = style
        chromeHeader.isDarkAppearance = dark
        chromeHeader.frame = layout.header

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        zoomLayerHost.frame = layout.body
        zoomLayerHost.bounds = layout.bodyBounds
        preview?.frame = layout.preview
        overlay?.frame = layout.preview

        stageContainer.layer?.cornerRadius = layout.corner
        stageContainer.layer?.masksToBounds = false
        stageContainer.layer?.borderWidth = style == .none ? 0 : 1
        stageContainer.layer?.borderColor = EditorDesign.separator(dark: dark).withAlphaComponent(dark ? 0.9 : 0.95).cgColor
        stageContainer.layer?.shadowColor = NSColor.black.cgColor
        stageContainer.layer?.shadowOpacity = style == .none ? 0 : (dark ? 0.45 : 0.16)
        stageContainer.layer?.shadowRadius = style == .floatingPanel || style == .widget ? 18 : 10
        stageContainer.layer?.shadowOffset = CGSize(width: 0, height: -4)

        zoomLayerHost.layer?.cornerRadius = layout.bodyCorner
        zoomLayerHost.layer?.masksToBounds = style != .none
        CATransaction.commit()

        if let label = performanceLabel, !label.isHidden {
            label.frame = PreviewStageLayout.performanceLabel(width: label.intrinsicContentSize.width, in: bounds.size)
        }
    }

    func previewPoint(fromWindowPoint windowPoint: CGPoint) -> CGPoint? {
        guard let preview else { return nil }
        let point = preview.convert(windowPoint, from: nil)
        return preview.bounds.contains(point) ? point : nil
    }

    func windowRect(fromPreviewRect rect: CGRect) -> NSRect {
        zoomLayerHost.convert(rect, to: nil)
    }

    override func draw(_ dirtyRect: NSRect) {
        let dark = isDark
        EditorDesign.canvasBackground(dark: dark).setFill()
        dirtyRect.fill()
        guard preset.frameStyle != .none else { return }
        let dotColor = EditorDesign.muted(dark: dark).withAlphaComponent(dark ? 0.16 : 0.22)
        dotColor.setFill()
        let step: CGFloat = 18
        let startX = floor(dirtyRect.minX / step) * step
        let startY = floor(dirtyRect.minY / step) * step
        var y = startY
        while y <= dirtyRect.maxY {
            var x = startX
            while x <= dirtyRect.maxX {
                NSRect(x: x, y: y, width: 1, height: 1).fill()
                x += step
            }
            y += step
        }
    }
}

private final class FlippedStageView: NSView {
    override var isFlipped: Bool { true }
}

private final class PreviewDeviceChromeView: NSView {
    var style: LoomPreviewFrameStyle = .floatingPanel { didSet { needsDisplay = true } }
    var titleText: String = "Preview" { didSet { needsDisplay = true } }
    var isDarkAppearance: Bool = false { didSet { needsDisplay = true } }

    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        let dark = isDarkAppearance
        let radius: CGFloat = style == .floatingPanel ? 14 : 10
        let path = NSBezierPath()
        path.move(to: NSPoint(x: 0, y: bounds.height))
        path.line(to: NSPoint(x: 0, y: radius))
        path.appendArc(withCenter: NSPoint(x: radius, y: radius), radius: radius, startAngle: 180, endAngle: 270, clockwise: false)
        path.line(to: NSPoint(x: bounds.width - radius, y: 0))
        path.appendArc(withCenter: NSPoint(x: bounds.width - radius, y: radius), radius: radius, startAngle: 270, endAngle: 0, clockwise: false)
        path.line(to: NSPoint(x: bounds.width, y: bounds.height))
        path.close()
        EditorDesign.chromeBackground(dark: dark).setFill()
        path.fill()

        EditorDesign.separator(dark: dark).setFill()
        NSRect(x: 0, y: bounds.height - 1, width: bounds.width, height: 1).fill()

        if style == .floatingPanel {
            let colors: [NSColor] = [EditorDesign.color(0xFF5F57), EditorDesign.color(0xFEBC2E), EditorDesign.color(0x28C840)]
            for (i, c) in colors.enumerated() {
                c.setFill()
                NSBezierPath(ovalIn: NSRect(x: 11 + CGFloat(i) * 14, y: bounds.midY - 4.5, width: 9, height: 9)).fill()
            }
        }
        let title = LoomCoreTextBackend.Label(titleText, font: .systemFont(ofSize: 11, weight: .semibold),
                                               color: EditorDesign.secondary(dark: dark).cgColor, alignment: .center, lineBreak: .byTruncatingMiddle)
        let insetX: CGFloat = style == .floatingPanel ? 58 : 12
        title.draw(in: NSRect(x: insetX, y: bounds.midY - 7, width: max(20, bounds.width - insetX * 2), height: 15))
    }
}

final class InspectOverlay: NSView {
    var inspecting = false {
        didSet { window?.invalidateCursorRects(for: self) }
    }
    var onHover: ((CGPoint?) -> Void)?
    var onPick: ((CGPoint) -> Void)?
    private var tracking: NSTrackingArea?

    override var isFlipped: Bool { true }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard inspecting || NSEvent.modifierFlags.contains(.option) else { return nil }
        return super.hitTest(point)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let t = tracking { removeTrackingArea(t) }
        let t = NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self)
        addTrackingArea(t)
        tracking = t
    }

    override func mouseMoved(with event: NSEvent) {
        guard inspecting || event.modifierFlags.contains(.option) else { return onHover?(nil) ?? () }
        onHover?(event.locationInWindow)
    }

    override func mouseExited(with event: NSEvent) { onHover?(nil) }

    override func mouseDown(with event: NSEvent) { onPick?(event.locationInWindow) }

    override func resetCursorRects() {
        if inspecting { addCursorRect(bounds, cursor: .crosshair) }
    }
}
