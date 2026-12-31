import Foundation
import LoomApp
import LoomCore

private final class PageImages: LoomImageSource {
    weak var page: Page?
    let version: (String) -> UInt64?
    init(_ page: Page, _ version: @escaping (String) -> UInt64?) { self.page = page; self.version = version }

    func handles(_ name: String) -> Bool { version(name) != nil }
    func contentIdentity(_ name: String) -> String { "\(name):\(version(name) ?? 0)" }
    func imageSize(_ name: String, scale: CGFloat) -> CGSize? { nil }
    func loadImage(_ name: String, size: CGSize, scale: CGFloat, update: @escaping (LoomPixelImage?, Bool) -> Void) -> LoomImageRequest? {
        loadImage(name, size: size, scale: scale, options: LoomImageOptions(), update: update)
    }
    func loadImage(_ name: String, size: CGSize, scale: CGFloat, options: LoomImageOptions, update: @escaping (LoomPixelImage?, Bool) -> Void) -> LoomImageRequest? {
        guard let page, let version = version(name),
              let pixels = LoomRuntimeLimits.bitmap(width: size.width, height: size.height, scale: scale) else { return nil }
        let spec = MediaRequest(width: pixels.width, height: pixels.height, size: size, scale: scale, version: version, options: options)
        return LoomImageRequest(cancel: page.media(name, request: spec) { media, picture, animated in
            guard let media else { update(picture, animated); return true }
            #if os(macOS) && !LOOM_PORTABLE
            guard let image = LoomBitmap.image(media.pixels, width: media.width, height: media.height, bytesPerRow: media.stride,
                                               space: LoomRasterSpace.sRGB, bits: 8, format: LoomBitmap.bgra) else { return false }
            #else
            guard let image = LoomPixelGrid(width: media.width, height: media.height, bytesPerRow: media.stride, pixels: Array(media.pixels)).image else { return false }
            #endif
            update(image, false)
            return true
        })
    }
}

private extension LoomUIContext {
    func applying(_ environment: LoomApp.Environment) -> Self {
        var next = self
        if !environment.language.isEmpty { next.locale = Locale(identifier: environment.language) }
        if !environment.palette.isEmpty { next.theme.colors.merge(environment.palette.mapValues(LoomTheme.rgba)) { $1 } }
        if environment.typeScale != 1 {
            next.theme.fontSizes = theme.fontSizes.mapValues { ($0.0 * CGFloat(environment.typeScale), $0.1) }
            next.theme.nativeFonts = [:]
        }
        return next
    }

    mutating func bind(_ page: Page, document: Document, trust: LoomTrust) throws {
        guard libraries.violation(document, trust: trust) == nil else { throw PageFailure(.refused, .open) }
        let missing = document.functions.filter { libraries.isUnimplemented($0) }
        if missing.isEmpty { return }
        libraries = libraries.merged(with: LoomLibraries([]))
        for name in missing {
            if let f = libraries.function(name, kind: .async), !libraries.isImplemented(f) {
                libraries.implementAsync(name) { [weak page] args, call in
                    guard let page else { return }
                    call.onCancel(page.call(name, args, .async) { result in
                        switch result {
                        case let .success(value): call.reply(value)
                        case let .failure(error): call.fail(error.value ?? .string(error.reason.rawValue))
                        }
                    })
                }
            }
            if let f = libraries.function(name, kind: .source), !libraries.isImplemented(f) {
                libraries.implementSource(name) { [weak page] args, _, publish in
                    page?.call(name, args, .source) { [weak page] result in
                        switch result {
                        case let .success(value): publish(value)
                        case let .failure(error): page?.sourceFailed(error)
                        }
                    } ?? {}
                }
            }
            if let f = libraries.function(name, kind: .action), !libraries.isImplemented(f) {
                libraries.implementAction(name) { [weak page] args, _ in page?.call(name, args, .action) }
            }
        }
    }
}

public extension LoomView {
    func followPageScroll(_ report: @escaping (any LoomScrollMetrics) -> Void) { onScroll = report }

    func interactiveRegion(at point: CGPoint) -> (id: String, frame: CGRect)? {
        guard let element = interactiveElement(at: point), !element.style.id.isEmpty else { return nil }
        return (element.style.id, rect(of: element))
    }

    static func destination<Host: LoomPlatformView>(id: DocumentID, document: Document, context: LoomUIContext, frame: CGRect, trust: LoomTrust,
                            mediaVersion: ((String) -> UInt64?)? = nil, mount: @escaping (Host) -> Void) -> Destination {
        Destination { page, requested, values, environment in
            guard requested == id else { throw PageFailure(.missing, .open) }
            guard values.keys.allSatisfy({ document.slot(named: $0) != nil }) else { throw PageFailure(.missing, .open) }
            var base = context
            try base.bind(page, document: document, trust: trust)
            #if os(macOS) && !LOOM_PORTABLE
            if #available(macOS 14.0, *), base.platform.directPage == id, trust != .app { throw PageFailure(.refused, .open) }
            if #available(macOS 14.0, *), trust == .app, LoomMacPageView.self is Host.Type, base.platform.opensDirectly(document, id: id) {
                let view = LoomMacPageView(page: page, document: document, context: base.applying(environment), values: values, frame: frame,
                                           images: mediaVersion.map { PageImages(page, $0) })
                guard let host = view as? Host else { throw PageFailure(.unavailable, .open) }
                try page.attach(view.session) { next in view.apply(next, context: base.applying(next)) }
                mount(host)
                guard !page.closed else { return }
                view.session.activateSources()
                if !page.closed { view.apply(environment, context: nil) }
                return
            }
            #endif
            let view = LoomView(document: document, context: base.applying(environment), initialState: values, frame: frame,
                                images: mediaVersion.map { PageImages(page, $0) }, trust: trust, startsSources: false, rendersInitially: false)
            guard let host = view as? Host else { throw PageFailure(.unavailable, .open) }
            try page.attach(view.runtime) { next in view.apply(next, context: base.applying(next)) }
            view.onEmit = { [weak page] in page?.emit($0, $1) }
            view.apply(environment, context: nil)
            mount(host)
            view.startSources()
            view.updateNow()
        }
    }

    fileprivate func apply(_ environment: LoomApp.Environment, context: LoomUIContext?) {
        performPresentationUpdate {
            userInterfaceLayoutDirection = environment.direction == .rightToLeft ? .rightToLeft : .leftToRight
            if let context { update(context: context) }
            runtime.set(LoomDisplaySettings.motionSlot, .bool(environment.reducedMotion))
            #if !LOOM_PORTABLE
            rustPage?.reducesMotion = environment.reducedMotion
            #endif
        }
    }
}

public protocol LoomPageView: LoomSplitPane, LoomHostFramedControl, LoomThemeReader where Self: LoomPlatformView {
    var images: LoomImageSource? { get set }
    var media: LoomNativeControlFactory? { get set }
    var mediaMeasure: LoomNativeControlMeasure? { get set }
    var hostedLayers: LoomHostedLayerFactory? { get set }
    var acceptsFocus: Bool { get set }
    var structuralAnimation: Double { get set }
    var sounds: LoomAudioAssetSource? { get set }
    var onUpdate: ((LoomMetrics) -> Void)? { get set }
    var onWindowChange: ((LoomWindowChange) -> Void)? { get set }
    var firstMouse: ((LoomPlatformEvent?) -> Bool)? { get set }
    var onFrameSizeChange: ((CGSize, CGSize) -> Void)? { get set }
    var onHostHide: (() -> Void)? { get set }
    var onHostUnhide: (() -> Void)? { get set }
    var shouldScroll: ((LoomPlatformEvent) -> Bool)? { get set }
    var makeRevealIcon: LoomRevealIconFactory? { get set }
    var allowsRevealDirection: ((CGFloat) -> Bool)? { get set }
    var onRevealChange: ((String?) -> Void)? { get set }
    var isRevealActive: Bool { get }
    var isRevealOpen: Bool { get }
    var isTrackingReveal: Bool { get }
    func closeReveal(animated: Bool)
    var allowsHitTest: ((CGPoint) -> Bool)? { get set }
    var hitTestRegions: [CGRect]? { get set }
    var claimsHitBeforeSubviews: ((CGPoint) -> Bool)? { get set }
    var claimsUnhandledHit: ((CGPoint) -> Bool)? { get set }
    var passesThroughNonInteractive: Bool { get set }
    var passesThroughUnpainted: Bool { get set }
    var theme: LoomTheme { get }
    var backgroundToken: String { get set }
    var aboveNativesInScrolls: Bool { get set }
    var liftsContentOverMedia: Bool { get set }
    var pagerBlocksSwipeBack: Bool { get }
    var tracksPointerInActiveApp: Bool { get set }
    var tracksPointerDuringDrag: Bool { get set }
    var pointerTrackingRects: [CGRect]? { get set }
    var pausesWhenInactive: Bool { get set }
    var menuEvent: LoomPlatformEvent? { get }
    var onHostPointerMove: ((CGPoint?) -> Void)? { get set }
    var onHostPrimaryPointer: ((LoomPlatformEvent, CGPoint) -> Bool)? { get set }
    var onHostSecondaryPointer: ((LoomPlatformEvent, CGPoint) -> Bool)? { get set }
    var hostHitTest: ((CGPoint, () -> LoomPlatformView?) -> LoomPlatformView?)? { get set }
    var horizontalScrollClaim: ((CGPoint) -> Bool)? { get set }
    var dragThreshold: CGFloat { get set }
    var onHostLayout: (() -> Void)? { get set }
    var onHostScrollWheel: ((LoomPlatformEvent) -> Bool)? { get set }
    var onWindowWillChange: ((LoomPlatformWindow?) -> Void)? { get set }
    func measurePage(in size: CGSize) -> CGSize
    func revealWhenReady(id: String, flash: Bool)
    var windowAttachment: UInt64 { get }
    var windowOverlays: [LoomWindowOverlay] { get set }
    var hasTextInput: Bool { get }
    func firstTextInputResponder() -> LoomPlatformResponder?
    var hasPendingUpdate: Bool { get }
    func updateNow()
    func invalidateMedia(_ matching: (String) -> Bool)
    func releaseNative(id: String) -> LoomPlatformView?
    func interactiveRegion(at point: CGPoint) -> (id: String, frame: CGRect)?
    func attachmentLayer(id: String) -> LoomPlatformLayer?
    func snapshot(id: String, scale: CGFloat?) -> LoomPixelImage?
    func setScrollInsets(top: CGFloat, bottom: CGFloat)
    var scrollElasticity: LoomScrollElasticity { get set }
    func followPageScroll(_ report: @escaping (any LoomScrollMetrics) -> Void)
    var selectedPageText: (id: String, range: NSRange, text: String)? { get }
    func clearTextSelection(inID id: String)
    var focusedFieldId: String? { get }
    var hasEnteredText: Bool { get }
    @discardableResult func paste(_ text: String) -> Bool
    func shake(id: String, silent: Bool)
    func shakeWhole(id: String)
    func revealMinimalWhenReady(id: String, edge: String, previous: String?)
    func textInputResponder(id: String) -> LoomPlatformResponder?
    @discardableResult func focusField(id: String, selectAll: Bool) -> Bool
    @discardableResult func reveal(id: String, animated: Bool, flash: Bool) -> Bool
}

public final class LoomApplicationPage: PageEvents {
    public private(set) var platformView: (any LoomPageView)!
    public var view: LoomView! { platformView as? LoomView }
    public private(set) var page: Page?
    private weak var requests: PageEvents?
    private var base: LoomUIContext
    public var onReady: (() -> Void)?
    public var onEvent: ((String, [LoomApp.Value]) -> Void)?
    public var onFailure: ((PageFailure) -> Void)?
    private let id: String

    public init(id: String?, document: Document, context: LoomUIContext, initialState: [String: LoomApp.Value], frame: CGRect,
                images: LoomImageSource? = nil, media: LoomNativeControlFactory? = nil, mediaMeasure: LoomNativeControlMeasure? = nil,
                layers: LoomHostedLayerFactory? = nil, trust: LoomTrust, hostTextRegistry: LoomHostText? = nil, events: PageEvents? = nil, mountsPlatformView: Bool = true) {
        (self.id, requests, base) = (id ?? "embedded", events, context)
        #if os(macOS) && !LOOM_PORTABLE
        if #available(macOS 14.0, *), mountsPlatformView, hostTextRegistry == nil, trust == .app, context.platform.opensDirectly(document, id: self.id) {
            let destination = Destination { [self] page, _, values, _ in
                if requests != nil { try base.bind(page, document: document, trust: trust) }
                let delivery = document.has(.image) || document.has(.media) ? PageImages(page) { [weak self] name in
                    guard let images = self?.platformView?.images, images.handles(name) else { return nil }
                    return UInt64(bitPattern: Int64(images.contentIdentity(name).hashValue))
                } : nil
                let host = LoomMacPageView(page: page, document: document, context: base, values: values, frame: frame, images: delivery, media: media, mediaMeasure: mediaMeasure, layers: layers, source: images)
                platformView = host
                try page.attach(host.session) { [weak self] environment in
                    host.apply(environment, context: self?.base.applying(environment))
                }
            }
            perform { page = try Page(self.id, destination, initialState, .init(), self) }
            return
        }
        #endif
        connect(LoomView(document: document, context: context, initialState: initialState, frame: frame, images: images,
                         media: media, layers: layers, trust: trust, startsSources: false, rendersInitially: false, hostTextRegistry: hostTextRegistry))
        if let mediaMeasure { view.mediaMeasure = mediaMeasure }
    }

    public init(id: String?, view: LoomView, context: LoomUIContext, events: PageEvents? = nil) {
        (self.id, requests, base) = (id ?? "embedded", events, context)
        connect(view)
    }

    private func connect(_ view: LoomView) {
        if platformView !== view {
            platformView = view
            onEvent = view.onEmit
            view.onEmit = { [weak self] name, args in
                if let page = self?.page, !page.closed { page.emit(name, args) }
                else { self?.onEvent?(name, args) }
            }
        }
        let destination = Destination { [self] page, _, _, _ in
            try page.attach(view.runtime, reportsPresentation: false) { [weak self] environment in
                view.apply(environment, context: self?.base.applying(environment))
            }
            if requests != nil {
                let libraries = base.libraries
                try base.bind(page, document: view.runtime.document, trust: view.runtime.trust)
                if libraries !== base.libraries { view.runtime.adopt(libraries: view.completedLibraries(base.libraries)) }
            }
        }
        perform { page = try Page(id, destination, [:], .init(), self) }
    }

    deinit { page?.cancellationEvents = requests; page?.close() }

    public func startSources() {
        (view?.runtime ?? page?.session)?.activateSources()
        #if os(macOS) && !LOOM_PORTABLE
        (platformView as? LoomMacPageView)?.apply(.init(), context: nil)
        #endif
    }

    @discardableResult public func handle(_ name: String, _ arguments: [LoomApp.Value] = [], directInput: Bool = false) -> Bool {
        view?.handle(name, arguments, directInput: directInput) ?? page?.session?.handle(name, arguments, directInput: directInput) ?? false
    }
    public func value(of slot: String) -> LoomApp.Value? { (view?.runtime ?? page?.session)?.value(of: slot) }

    public func listHeight(measureOutside: LoomApp.Value?) -> CGFloat {
        var reply = page?.session?.handle?.observe([.string("listHeight"), measureOutside ?? .null, .bool(measureOutside?.isTruthy == true)])
        return CGFloat(reply?.double() ?? 0)
    }

    public func update(context: LoomUIContext, themeOnly: Bool = false) {
        let apply = { [self] in
            if themeOnly { base.theme = context.theme }
            else {
                var next = context
                if requests != nil, let page, let session = page.session { try next.bind(page, document: session.document, trust: session.trust) }
                base = next
            }
            #if os(macOS) && !LOOM_PORTABLE
            if let host = platformView as? LoomMacPageView { return host.apply(.init(), context: base) }
            #endif
            if themeOnly { view.update(theme: context) }
            else { view.update(context: base); view.runtime.restoreDeferredFlush() }
        }
        perform {
            if let page, !page.closed { try page.updateHost(apply) }
            else { try apply() }
        }
    }

    public func reload(context: LoomUIContext, document: Document, preservingInteraction: Bool = true, bindLazyRowResources: ((LoomView) -> Void)? = nil) {
        guard let view else { onFailure?(PageFailure(.unavailable, .update)); return }
        let old = view.runtime
        var context = context
        if requests != nil, old.document == document, let page {
            do { try context.bind(page, document: document, trust: old.trust) }
            catch { onFailure?(PageFailure(.refused, .update)); return }
        }
        if preservingInteraction { view.reload(context: context, document: document, bindLazyRowResources: bindLazyRowResources) }
        else { view.update(context: context, document: document, bindLazyRowResources: bindLazyRowResources) }
        base = context
        if view.runtime !== old { page?.close(); page = nil; connect(view) }
    }

    private func perform(_ body: () throws -> Void) {
        do { try body() }
        catch let error as PageFailure { onFailure?(error) }
        catch { onFailure?(PageFailure(.transport, .open)) }
    }

    public func set(_ values: [String: LoomApp.Value]) {
        if let page, !page.closed, view?.runtime.answering != true { perform { try page.setFields(values, ignoringMissing: true) } }
        else { for (name, value) in values { view?.set(name, value) } }
    }

    public func action(_ page: Page, name: String, arguments: [LoomApp.Value]) { onEvent?(name, arguments) }
    public func ready(_ page: Page) { onReady?() }
    public func needRows(_ page: Page, list: String, after: RowID?, limit: Int) { onEvent?("needRows", [.string(list), after.map(LoomApp.Value.string) ?? .null, .int(limit)]) }
    public func call(_ page: Page, request: Request, library: String, function: String, arguments: [LoomApp.Value]) {
        guard let requests else { return perform { try page.reply(to: request, result: .failure(PageFailure(.unavailable, .call))) } }
        requests.call(page, request: request, library: library, function: function, arguments: arguments)
    }
    public func cancel(_ page: Page, request: Request) { requests?.cancel(page, request: request) }
    public func mediaNeeded(_ page: Page, ticket: Ticket, source: String, request: MediaRequest) {
        let update: (LoomPixelImage?, Bool) -> Void = { [weak page, weak ticket] image, animated in
            guard let ticket else { return }
            if Thread.isMainThread { page?.deliver(ticket, picture: image, animated: animated) }
            else { DispatchQueue.main.async { page?.deliver(ticket, picture: image, animated: animated) } }
        }
        let images = platformView.images, transforms = images?.appliesTransforms(source) == true
        let load = transforms ? images?.loadImage(source, size: request.size, scale: request.scale, options: request.options, update: update)
            : images?.loadImage(source, size: request.size, scale: request.scale, update: update)
        ticket.provider = load
        if load == nil, ticket.pending { try? page.deliver(ticket, result: .failure(PageFailure(.missing, .deliver))) }
    }
    public func mediaReleased(_ page: Page, ticket: Ticket) {
        ticket.provider?.cancel()
        ticket.provider = nil
    }
    public func failed(_ page: Page, failure: PageFailure) { onFailure?(failure) }
}
