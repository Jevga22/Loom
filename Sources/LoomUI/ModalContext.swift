import AppKit
import LoomCore

public enum LoomModalMorphContext {
    public struct Snapshot {
        public let image: CGImage
        public let screenRect: CGRect

        public init(image: CGImage, screenRect: CGRect) {
            self.image = image
            self.screenRect = screenRect
        }
    }

    public static let snapshotMaxAge: CFAbsoluteTime = 0.4
    public static let ownerMaxAge: CFAbsoluteTime = 60

    public static var acceptsOwner: (NSView) -> Bool = { view in
        view is LoomAttributedText || view is LoomPresentationHost
    }

    public private(set) static var current: (() -> NSView?)?
    public private(set) static var currentRegion: (() -> InteractionContentAnchor.Region?)?

    public static func withRegion<Result>(_ region: (() -> InteractionContentAnchor.Region?)?, perform action: () throws -> Result) rethrows -> Result {
        let previous = currentRegion
        currentRegion = region
        defer { currentRegion = previous }
        return try action()
    }

    private static var pending: Snapshot?
    private static var pendingTime: CFAbsoluteTime = 0
    private static var generation = 0
    private static weak var owner: NSView?
    private static var ownerTime: CFAbsoluteTime = 0

    public static func withSource<Result>(_ source: (() -> AnyObject?)?, perform action: () throws -> Result) rethrows -> Result {
        let previous = current
        current = source.map { source in { source() as? NSView } }
        defer { current = previous }
        return try action()
    }

    public static func withSource<Result>(host: AnyObject?, perform action: () throws -> Result) rethrows -> Result {
        try withSource((host as? NSView).map { view in { [weak view] in view } } ?? current, perform: action)
    }

    public static func register(image: CGImage, screenRect: CGRect) {
        pending = Snapshot(image: image, screenRect: screenRect)
        pendingTime = CFAbsoluteTimeGetCurrent()
        generation += 1
        let registered = generation
        DispatchQueue.main.asyncAfter(deadline: .now() + snapshotMaxAge + 0.05) {
            if generation == registered { pending = nil }
        }
    }

    public static func clear() {
        pending = nil
    }

    public static var hasSnapshot: Bool { pending != nil }

    public static func consumeSnapshot() -> Snapshot? {
        defer { pending = nil }
        guard let pending, CFAbsoluteTimeGetCurrent() - pendingTime < snapshotMaxAge, pending.screenRect.width >= 1, pending.screenRect.height >= 1 else { return nil }
        return pending
    }

    public static func registerOwner(_ view: NSView) {
        guard acceptsOwner(view) else {
            owner = nil
            return
        }
        owner = view
        ownerTime = CFAbsoluteTimeGetCurrent()
    }

    public static func clearOwner(_ view: NSView) {
        if owner === view { owner = nil }
    }

    public static func consumeOwner() -> NSView? {
        defer { owner = nil }
        guard let view = owner, CFAbsoluteTimeGetCurrent() - ownerTime < ownerMaxAge, view.window != nil, view.bounds.width >= 1, view.bounds.height >= 1 else { return nil }
        return view
    }
}

public final class LoomModalOverlayPresentation: ModalOverlayHost {
    final class OverlayWindow: NSWindow {
        override var canBecomeKey: Bool { true }
        override var canBecomeMain: Bool { false }
    }

    private static let overlays = ModalOverlayRegistry<LoomModalOverlayPresentation>()

    public static var presentationParent: (NSWindow) -> NSWindow? = { _ in nil }

    public let window: NSWindow
    public private(set) weak var sourceWindow: NSWindow?
    public private(set) weak var mainWindow: NSWindow?
    private var observers: [NSObjectProtocol] = []
    let hostedPresentation: AnyObject?
    private var removeHostedCloseObserver: (() -> Void)?

    public static func resolve(for requested: NSWindow) -> LoomModalOverlayPresentation? {
        overlays.resolve(
            for: requested,
            keyWindow: { NSApp.keyWindow },
            parent: { presentationParent($0) },
            isVisible: { $0.isVisible },
            create: LoomModalOverlayPresentation.init(main:source:)
        )
    }

    public static func adopt(
        window: NSWindow,
        main: NSWindow?,
        source: NSWindow?,
        retaining host: AnyObject,
        observeClosing: (@escaping () -> Void) -> (() -> Void)
    ) -> LoomModalOverlayPresentation {
        overlays.adopt(window: window, host: host) {
            let presentation = LoomModalOverlayPresentation(window: window, main: main, source: source, host: host)
            presentation.removeHostedCloseObserver = observeClosing { [weak presentation] in
                guard let presentation else { return }
                LoomModalView.dismissAll(in: presentation)
            }
            return presentation
        }
    }

    private init(window: NSWindow, main: NSWindow?, source: NSWindow?, host: AnyObject) {
        self.window = window
        mainWindow = main
        sourceWindow = source
        hostedPresentation = host
    }

    private init(main: NSWindow, source: NSWindow) {
        mainWindow = main
        sourceWindow = source
        hostedPresentation = nil
        let window = OverlayWindow(contentRect: .zero, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isOpaque = false
        window.backgroundColor = .clear
        window.hasShadow = false
        window.isReleasedWhenClosed = false
        window.isMovableByWindowBackground = false
        window.level = source.level
        window.collectionBehavior = [.fullScreenAuxiliary]
        window.appearance = main.appearance
        window.colorSpace = main.colorSpace
        window.contentView?.wantsLayer = true
        self.window = window
        updateFrame()
        source.addChildWindow(window, ordered: .above)
        for name in [NSWindow.didResizeNotification, NSWindow.didMoveNotification] {
            observers.append(NotificationCenter.default.addObserver(forName: name, object: main, queue: .main) { [weak self] _ in
                self?.updateFrame()
            })
        }
        for closing in [main, source] {
            observers.append(NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: closing, queue: .main) { [weak self] _ in
                guard let self else { return }
                LoomModalView.dismissAll(in: self)
            })
        }
    }

    deinit {
        removeHostedCloseObserver?()
        guard hostedPresentation == nil else { return }
        let wasKey = window.isKeyWindow
        window.parent?.removeChildWindow(window)
        window.orderOut(nil)
        observers.forEach(NotificationCenter.default.removeObserver)
        if wasKey, let sourceWindow, sourceWindow.isVisible {
            sourceWindow.makeKey()
        }
    }

    public func contains(_ window: NSWindow) -> Bool {
        self.window === window || mainWindow === window || sourceWindow === window
    }

    private func updateFrame() {
        guard let mainWindow, let view = mainWindow.contentView else { return }
        window.setFrame(mainWindow.convertToScreen(view.convert(view.bounds, to: nil)), display: true)
    }
}

public protocol InteractionContentViewProtocol: AnyObject {
    func contentInteractionView(for stableId: AnyHashable, animateIn: Bool) -> NSView?
    func contentInteractionAnchor(for stableId: AnyHashable, animateIn: Bool) -> InteractionContentAnchor?
    func interactionControllerDidFinishAnimation(interactive: Bool, for stableId: AnyHashable)
    func addAccesoryOnCopiedView(for stableId: AnyHashable, view: NSView)
}

public extension InteractionContentViewProtocol {
    func contentInteractionView(for stableId: AnyHashable, animateIn: Bool) -> NSView? { nil }
    func addAccesoryOnCopiedView(for stableId: AnyHashable, view: NSView) {}

    func contentInteractionAnchor(for stableId: AnyHashable, animateIn: Bool) -> InteractionContentAnchor? {
        contentInteractionView(for: stableId, animateIn: animateIn).map(InteractionContentAnchor.init(view:))
    }
}

public struct InteractionContentAnchor {
    public struct Region {
        public let view: NSView
        public let rect: NSRect

        public init(view: NSView, rect: NSRect) {
            self.view = view
            self.rect = rect
        }

        public init(host: LoomHost, rect: CGRect) { self.init(view: host as! NSView, rect: rect) }
    }

    public struct Resolved {
        public let screenFrame: NSRect
        fileprivate let view: NSView
        fileprivate let region: NSRect?

        public func frame(in target: NSView) -> NSRect? {
            guard let window = target.window else { return nil }
            let frame = target.convert(window.convertFromScreen(screenFrame), from: nil)
            return InteractionContentAnchor.isValid(frame) ? frame : nil
        }

        public func snapshotView() -> NSView? {
            guard let region else { return view.copy() as? NSView }
            let snapshot = NSView(frame: NSRect(origin: .zero, size: region.size))
            snapshot.wantsLayer = true
            snapshot.layer?.contents = LoomModalMorph.controlImage(view, rect: region)
            return snapshot
        }

        public func transitionImage() -> LoomImage? {
            if let region {
                return LoomModalMorph.controlImage(view, rect: region).map { LoomImage($0, size: region.size) }
            }
            guard let snapshot = snapshotView(), let contents = snapshot.layer?.contents,
                  CFGetTypeID(contents as CFTypeRef) == CGImage.typeID else { return nil }
            return LoomImage(contents as! CGImage, size: snapshot.frame.size)
        }
    }

    private let source: () -> (view: NSView, region: NSRect?)?

    public init(view: NSView) {
        source = { [weak view] in view.map { ($0, nil) } }
    }

    public init(host: LoomHost) { self.init(view: host as! NSView) }

    public func child(_ index: Int) -> InteractionContentAnchor? {
        source().flatMap { $0.view.subviews.indices.contains(index) ? InteractionContentAnchor(view: $0.view.subviews[index]) : nil }
    }

    public init(region: @escaping () -> Region?) {
        source = { region().map { ($0.view, $0.rect) } }
    }

    public var isAttached: Bool { source()?.view.window != nil }

    public func resolve() -> Resolved? {
        guard let source = source(), let window = source.view.window else { return nil }
        let rect = source.region ?? source.view.bounds
        guard Self.isValid(rect) else { return nil }
        let screenFrame = window.convertToScreen(source.view.convert(rect, to: nil))
        guard Self.isValid(screenFrame) else { return nil }
        return Resolved(screenFrame: screenFrame, view: source.view, region: source.region)
    }
}
