import AppKit
import LoomCore

public final class LoomDocumentModalView: LoomPresentationSlot {
    final class ContentSlot: LoomNativeSlot {
        let view: NSView

        init(wrapper: NSView) {
            view = wrapper
        }
    }

    public final class HostedControl: LoomNativeControl {
        public let view: NSView

        public init(view: NSView) {
            self.view = view
        }

        public func update(_ element: Element, theme: LoomTheme, animated: Bool) {}
    }

    typealias Carrier = LoomDocumentModalCarrier

    public let loomView: LoomView
    public let containerHost = LoomPresentationHost(frame: .zero)
    public let contentView = LoomLayerSlot(interactive: true).view
    let contentControl: ContentSlot
    public var isOverlay = false
    public var redirectsMouse = false
    var isPassivePreview = false
    public var isMorphing = false
    public var onEvent: ((String, [Value]) -> Void)?
    public var onParentResize: ((NSSize) -> Void)?
    public var footerView: NSView?
    private let imageStore = LoomDocumentModalImageStore<CGImage>()
    private var presented = false
    private weak var presentedElement: Element?
    private var context: LoomUIContext

    public var images: [String: CGImage] {
        get { imageStore.images }
        set { imageStore.images = newValue }
    }

    public init(frame: NSRect, chrome: LoomDocumentModal.Chrome) {
        contentView.autoresizesSubviews = false
        contentView.setAccessibilityElement(false)
        contentView.layerContentsRedrawPolicy = .never
        contentControl = ContentSlot(wrapper: contentView)
        imageStore.images = chrome.images
        footerView = chrome.footerView
        let chromeContext = imageStore.context(chrome.context)
        context = chromeContext
        loomView = LoomView(document: chrome.document, context: chromeContext, initialState: chrome.state, frame: NSRect(origin: .zero, size: frame.size), trust: .app, rendersInitially: false)
        super.init(frame: frame)
        route = { [weak self] hit, _ in
            guard let self else { return hit }
            return LoomDocumentModalViewPolicy.passesThrough(redirectsMouse: redirectsMouse, hitsChrome: hit === view || hit === loomView) ? nil : hit
        }
        view.layerContentsRedrawPolicy = .never
        view.autoresizingMask = [.width, .height]
        cursor = { LoomDocumentModal.host.arrowCursor() }
        loomView.autoresizingMask = [.width, .height]
        loomView.backgroundToken = "clear"
        loomView.acceptsFocus = false
        containerHost.followsElementFrame = true
        loomView.nativesFollowPaintOrder = true
        loomView.usesWindowPointerForPressTarget = { $0.kind == .button }
        loomView.media = { [weak self] element, _ in
            self?.makeMedia(element)
        }
        loomView.onEmit = { [weak self] event, args in
            self?.onEvent?(event, args)
        }
        loomView.onUpdate = { [weak self] _ in
            self?.syncContainer()
        }
        view.addSubview(loomView)
        LoomDocumentModalView.joinRunLoopCommit()
        presentContainer()
        if !presented || loomView.hasPendingUpdate { loomView.updateNow() }
        containerHost.frame = containerFrame
    }

    override var retainWhilePresented: Bool { true }
    override var passive: Bool { isPassivePreview }
    override var blocksScroll: Bool { LoomDocumentModalViewPolicy.blocksScroll(redirectsMouse: redirectsMouse) }

    override func resize(from previous: CGSize) {
        let newSize = bounds.size
        LoomDocumentModalView.joinRunLoopCommit()
        for (name, value) in LoomDocumentModalViewPolicy.resizeStateValues(size: newSize) {
            loomView.runtime.set(name, value)
        }
        loomView.frame = bounds
        loomView.updateNow()
        onParentResize?(newSize)
    }

    public var containerElement: Element? { loomView.element(id: "modal.container") }

    public var containerFrame: NSRect {
        guard let element = containerElement else { return .zero }
        return loomView.layoutFrame(of: element)
    }

    public var pageFrame: NSRect {
        LoomDocumentModal.relativeFrame(loomView.element(id: "modal.page").map { loomView.layoutFrame(of: $0) },
                                        container: containerFrame, missing: clipFrame)
    }

    public var clipFrame: NSRect {
        LoomDocumentModal.relativeFrame(loomView.element(id: "modal.content").map { loomView.layoutFrame(of: $0) },
                                        container: containerFrame, missing: containerHost.bounds)
    }

    @discardableResult
    private func presentContainer() -> Element? {
        guard let element = containerElement else {
            if presented {
                presented = false
                presentedElement = nil
                loomView.setPresentationHosts([])
                containerHost.removeFromSuperview()
            }
            return nil
        }
        if presentedElement === element { return element }
        if containerHost.superview == nil {
            loomView.addSubview(containerHost)
        }
        presented = true
        presentedElement = element
        loomView.setPresentationHosts([(element, containerHost)])
        return element
    }

    func reattachContainer(_ view: NSView) {
        guard view === containerHost else { return }
        loomView.addSubview(containerHost)
        containerHost.frame = containerFrame
    }

    private func syncContainer() {
        guard !isMorphing else { return }
        presentContainer()
    }

    public func set(_ values: [String: Value], animation: (duration: Double, curve: LoomCurve?)? = nil) {
        guard LoomDocumentModal.apply(values, to: loomView.runtime) else { return }
        LoomDocumentModalView.joinRunLoopCommit()
        if let animation { loomView.runtime.animateNextFlush(animation.duration, curve: animation.curve) }
        loomView.updateNow()
    }

    public func value(_ key: String) -> Value? {
        loomView.runtime.value(of: key)
    }

    public func refreshContent() {
        if let element = loomView.element(id: "modal.content") { contentControl.applySlot(element) }
    }

    public func update(context: LoomUIContext) {
        LoomDocumentModalView.joinRunLoopCommit()
        let chromeContext = imageStore.context(context)
        self.context = chromeContext
        loomView.update(context: chromeContext)
        refreshContent()
    }

    #if DEBUG
    public func reload(_ document: Document) {
        LoomDocumentModalView.joinRunLoopCommit()
        loomView.reload(context: context, document: document)
        refreshContent()
    }
    #endif

    public static func joinRunLoopCommit() {
        CATransaction.setValue(true, forKey: "modal.chrome")
    }

    func play(_ event: String, _ arguments: [Value], moving carriers: [Carrier] = [], content: NSView? = nil, flight: CALayer? = nil, holdsLastFrame: Bool = false, completion: (() -> Void)? = nil) {
        LoomDocumentModalView.joinRunLoopCommit()
        loomView.handle(event, arguments)
        LoomDocumentModalMotionPlan.run(carriers: carriers, movesValue: value("moves"), completion: completion) { carrier, id, end in
            switch carrier {
            case .chrome:
                return loomView.mirrorKeyframes(of: id, onto: view, holdsLastFrame: holdsLastFrame, completesWhenCut: true, completion: end)
            case .box:
                return loomView.mirrorKeyframes(of: id, onto: containerHost, holdsLastFrame: holdsLastFrame, completesWhenCut: true, completion: end)
            case .content:
                return content.map { loomView.mirrorKeyframes(of: id, onto: $0, holdsLastFrame: holdsLastFrame, completesWhenCut: true, completion: end) } ?? false
            case .flight:
                return flight.map { loomView.mirrorKeyframes(of: id, onto: $0, holdsLastFrame: holdsLastFrame, completesWhenCut: true, completion: end) } ?? false
            }
        }
        loomView.forgetKeyframeMirrors()
    }

    public func play(_ event: String, _ arguments: [Value], onto elements: [String: [String]]) {
        LoomDocumentModalView.joinRunLoopCommit()
        loomView.handle(event, arguments)
        for (carrier, ids) in elements {
            for id in ids {
                guard let layer = loomView.element(id: id)?.renderObject as? CALayer else { continue }
                loomView.mirrorKeyframes(of: "modal.motion." + carrier, onto: layer)
            }
        }
        loomView.forgetKeyframeMirrors()
    }

    private func makeMedia(_ element: Element) -> LoomNativeControl? {
        switch LoomDocumentModal.MediaSlot(element.style.image) {
        case .content: return contentControl
        case .footer: return footerView.map(HostedControl.init(view:))
        case nil: return nil
        }
    }
}

private extension LoomDocumentModalImageStore where Image == CGImage {
    func context(_ context: LoomUIContext) -> LoomUIContext {
        var context = context
        base = context.theme.images
        context.theme.images = { [weak self] in self?.image(named: $0) }
        return context
    }
}
