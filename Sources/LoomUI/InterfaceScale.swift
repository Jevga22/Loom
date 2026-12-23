import AppKit
@_exported import struct LoomGlassHosting.System

public struct LoomInterfaceScale: Equatable {
    public let factor: CGFloat
    public let backing: CGFloat
    public var density: CGFloat { backing * factor }
    public var pixel: CGFloat { 1 / density }

    public init(percent: Int, backing: CGFloat, display: CGSize = .zero) {
        let automatic = min(display.width / 1440, display.height / 900)
        let choice = percent == 0 ? ([2, 1.75, 1.5, 1.25, 1.1].first { automatic >= $0 } ?? 1) : CGFloat(percent) / 100
        factor = min(2, max(0.5, choice))
        self.backing = backing.isFinite && backing > 0 ? backing : 1
    }

    init(factor: CGFloat, density: CGFloat) {
        self.factor = factor
        backing = density / factor
    }

    func stroke(_ width: CGFloat) -> CGFloat {
        guard width > 0 else { return 0 }
        if width <= 1 / backing { return pixel }
        return factor == 1 ? width : (width * density).rounded() / density
    }

    func divider(_ frame: CGRect, slot: CGSize, vertical: Bool) -> CGRect {
        var ink = frame
        if vertical {
            if slot.width > 0 && slot.width <= 1 / backing { ink.size.width = pixel }
        } else if slot.height > 0 && slot.height <= 1 / backing {
            ink.size.height = pixel
        }
        return ink
    }

    public func viewport(_ size: CGSize) -> CGSize {
        CGSize(width: size.width / factor, height: size.height / factor)
    }

    public func points(_ length: CGFloat) -> CGFloat {
        (length * density).rounded() / backing
    }
}

extension NSWindow {
    var loomRasterScale: CGFloat { LoomWindowScale.shared.metrics(for: self).density }
}

public final class LoomWindowScale: NSObject {
    public static let shared = LoomWindowScale()
    public static let didChange = Notification.Name("LoomWindowScaleDidChange")
    public static let didLayout = Notification.Name("LoomWindowScaleDidLayout")
    private final class State {
        let documents = NSHashTable<LoomView>.weakObjects()
        var metrics: LoomInterfaceScale
        var minimum: CGSize?
        var appliedMinimum: CGSize?
        var applying = false
        var viewport: CGSize = .zero

        init(_ window: NSWindow) {
            metrics = LoomInterfaceScale(percent: 100, backing: window.backingScaleFactor)
        }
    }

    private let states = NSMapTable<NSWindow, State>.weakToStrongObjects()
    private var display: ((NSWindow) -> CGRect?)?
    public private(set) var percent = 100

    override init() {
        super.init()
        NotificationCenter.default.addObserver(self, selector: #selector(activated), name: NSWindow.didBecomeKeyNotification, object: nil)
        NotificationCenter.default.addObserver(self, selector: #selector(resized), name: NSWindow.didResizeNotification, object: nil)
        for event in [NSWindow.didChangeScreenNotification, NSWindow.didChangeBackingPropertiesNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(refreshWindow), name: event, object: nil)
        }
    }

    public func install(on window: NSWindow, percent: Int, display: @escaping (NSWindow) -> CGRect?) {
        self.display = display
        self.percent = percent
        register(window)
    }

    public func setPercent(_ value: Int) {
        guard value != percent else { return }
        percent = value
        refresh()
    }

    public func refresh() {
        apply(states.keyEnumerator().allObjects.compactMap { $0 as? NSWindow })
    }

    public func metrics(for window: NSWindow) -> LoomInterfaceScale {
        states.object(forKey: window)?.metrics ?? LoomInterfaceScale(percent: 100, backing: window.backingScaleFactor)
    }

    public func setMinimum(_ size: CGSize, for window: NSWindow) {
        guard let state = states.object(forKey: window) else { window.minSize = size; return }
        state.minimum = size
        updateMinimum(window, state: state, available: display?(window)?.size ?? .zero)
    }

    private func updateMinimum(_ window: NSWindow, state: State, available: CGSize) {
        guard let minimum = state.minimum else { return }
        func limit(_ value: CGFloat, _ extent: CGFloat, _ maximum: CGFloat, _ visible: CGFloat) -> CGFloat {
            min(value, extent, maximum, visible > 0 ? visible : value)
        }
        let frame = window.frame.size
        let maximum = window.maxSize
        let size = CGSize(width: limit(minimum.width, frame.width, maximum.width, available.width),
                          height: limit(minimum.height, frame.height, maximum.height, available.height))
        guard state.appliedMinimum != size else { return }
        state.appliedMinimum = size
        window.minSize = size
    }

    @objc private func activated(_ notification: Notification) {
        guard let window = notification.object as? NSWindow, states.object(forKey: window) == nil, display?(window) != nil else { return }
        register(window)
    }

    @objc private func resized(_ notification: Notification) {
        guard let window = notification.object as? NSWindow, let state = states.object(forKey: window),
              !state.applying, state.metrics.factor != 1 else { return }
        resizeContent(window, state: state, from: state.viewport)
    }

    private func resizeContent(_ window: NSWindow, state: State, from old: CGSize) {
        guard let root = window.contentView else { return }
        let size = state.metrics.viewport(root.frame.size)
        state.viewport = size
        if root.bounds.size != size { root.setBoundsSize(size) }
        if root.autoresizesSubviews && old != size {
            root.resizeSubviews(withOldSize: CGSize(width: root.frame.width + old.width - size.width,
                                                    height: root.frame.height + old.height - size.height))
        }
        root.needsLayout = true
    }

    @objc private func refreshWindow(_ notification: Notification) {
        guard let window = notification.object as? NSWindow, states.object(forKey: window) != nil else { return }
        apply([window])
    }

    private func register(_ window: NSWindow) {
        if states.object(forKey: window) == nil { states.setObject(State(window), forKey: window) }
        apply([window])
    }

    func attach(_ view: LoomView, to window: NSWindow) {
        guard display != nil else { return }
        if states.object(forKey: window) == nil {
            guard display?(window) != nil else { return }
            register(window)
        }
        guard let state = states.object(forKey: window) else { return }
        view.scaleController = self
        state.documents.add(view)
        if view.prepareScale(state.metrics), view.committed { view.update(force: true) }
    }

    private func apply(_ windows: [NSWindow]) {
        LoomLayerTransaction.joinRunLoopCommit()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        CATransaction.setAnimationDuration(0)
        for window in windows { apply(window) }
        CATransaction.commit()
    }

    private func apply(_ window: NSWindow) {
        guard let state = states.object(forKey: window), !state.applying, let root = window.contentView else { return }
        let available = display?(window) ?? .zero
        let next = LoomInterfaceScale(percent: percent, backing: window.backingScaleFactor, display: available.size)
        let previous = state.metrics
        state.applying = true
        defer { state.applying = false }
        state.metrics = next
        updateMinimum(window, state: state, available: available.size)
        guard previous != next else { return }
        let documents = state.documents.allObjects.filter { $0.window === window }
        for view in documents { view.renderer.rescaling = true }
        defer { for view in documents { view.renderer.rescaling = false } }
        NotificationCenter.default.post(name: Self.didChange, object: window)
        let pending = documents.compactMap { view -> (LoomView, Int)? in
            view.prepareScale(next) ? (view, view.renderPasses) : nil
        }
        if previous.factor != next.factor {
            resizeContent(window, state: state, from: root.bounds.size)
            root.layoutSubtreeIfNeeded()
            NotificationCenter.default.post(name: Self.didLayout, object: window)
            if next.factor != 1, state.viewport != next.viewport(root.frame.size) {
                resizeContent(window, state: state, from: state.viewport)
                root.layoutSubtreeIfNeeded()
            }
        }
        for (view, passes) in pending where view.window === window {
            if view.committed && passes == view.renderPasses { view.update(force: true) }
            view.notifyThemeListeners()
        }
    }
}

public func floorToScreenPixels(_ scaleFactor: CGFloat, _ value: CGFloat) -> CGFloat {
    floor(value * scaleFactor) / scaleFactor
}

public func floorToScreenPixels(_ value: CGFloat) -> CGFloat {
    floorToScreenPixels(System.backingScale, value)
}

public extension CGSize {
    func multipliedByScreenScale() -> CGSize {
        let scale = System.backingScale
        return CGSize(width: width * scale, height: height * scale)
    }
}

public extension CGPoint {
    var toScreenPixel: CGPoint {
        CGPoint(x: floorToScreenPixels(x), y: floorToScreenPixels(y))
    }
}

public extension CGRect {
    var toScreenPixel: CGRect {
        CGRect(x: floorToScreenPixels(origin.x), y: floorToScreenPixels(origin.y), width: floorToScreenPixels(width), height: floorToScreenPixels(height))
    }
}
