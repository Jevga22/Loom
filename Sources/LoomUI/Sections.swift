import AppKit
import LoomCore
import LoomLayoutPlans

private final class LoomSectionSlot: LoomHostFramedControl {
    let view: NSView

    init(_ view: NSView) {
        self.view = view
    }

    func update(_ element: Element, theme: LoomTheme, animated: Bool) {}
}

private final class LoomSectionSlotSource {
    weak var sections: LoomSections?
}

public final class LoomSections {
    public static let settleDuration: CFTimeInterval = LoomPaging.settleDuration

    public let view: LoomView
    public var selectedIndex: Int { pages.selected }
    public var onSelect: ((Int) -> Void)?
    public var onPosition: ((CGFloat, Bool) -> Void)?
    public var canPage: ((NSPoint) -> Bool)?
    public var preparePage: ((Int) -> Void)?
    public var requestSelection: ((Int) -> Void)?
    public var routesWheelExternally = false
    public var onPageDetach: ((Int) -> Void)?

    private var contents: [NSView?]
    private var pages: SectionPages
    private let hostsContent: Bool
    private var renderedSlots: [String] = []
    private var paging = LoomPaging()
    private var monitor: Any?
    private var explicitLayoutDirection: NSUserInterfaceLayoutDirection?
    private var laidOutRightToLeft = false

    public convenience init(frame: NSRect, pages: [NSView], selected: Int = 0) {
        precondition(!pages.isEmpty)
        self.init(frame: frame, contents: pages, selected: selected, hostsContent: false)
    }

    public convenience init(frame: NSRect, count: Int, selected: Int = 0) {
        self.init(frame: frame, contents: Array(repeating: nil, count: LoomSectionsPlan.clampedPageCount(count)), selected: selected, hostsContent: true)
    }

    private init(frame: NSRect, contents: [NSView?], selected: Int, hostsContent: Bool) {
        self.contents = contents
        pages = SectionPages(count: contents.count, selected: selected)
        self.hostsContent = hostsContent
        let source = LoomSectionSlotSource()
        view = LoomView(document: LoomPlans.sections, frame: frame, media: { element, _ in source.sections?.slot(element.style.image) }, trust: .app)
        source.sections = self
        view.wantsLayer = true
        view.backgroundToken = "clear"
        view.layer?.masksToBounds = false
        view.autoresizesSubviews = false
        view.acceptsFocus = false
        view.onFrameSizeChange = { [weak self] _, _ in self?.layoutPages() }
        view.onHostLayout = { [weak self] in self?.followLayoutDirection() }
        view.onWindowWillChange = { [weak self] _ in self?.windowWillChange() }
        view.onWindowChange = { [weak self] change in
            guard case .attachment = change else { return }
            self?.windowDidChange()
        }
        view.hostHitTest = { [weak self] point, fallback in self?.hitTest(point, fallback) ?? fallback() }
        view.hostAccessibilityChildren = { [weak self] fallback in self?.accessibilityChildren() ?? fallback() }
        if hostsContent {
            view.hostAccessibilityHitTest = { [weak self] point, fallback in
                guard let self, LoomSectionsPlan.shouldHandleAccessibilityHit(hasWindow: self.view.window != nil, pageOrderCount: self.pages.order.count) else { return fallback() }
                guard let selected = self.contents[self.selectedIndex], selected.superview === self.view,
                      selected.accessibilityFrame().contains(point) else {
                    return self.view.accessibilityHitFallback?(point) ?? self.view
                }
                return selected.accessibilityHitTest(point) ?? selected
            }
        }
        laidOutRightToLeft = rightToLeft
        attach(selectedIndex)
        LoomView.liveSections.insert(self)
    }

    deinit {
        if let monitor { NSEvent.removeMonitor(monitor) }
    }

    public static func hosting(_ view: NSView) -> LoomSections? {
        LoomView.liveSections.live.first { $0.view === view }
    }

    public var frame: NSRect { view.frame }
    public var bounds: NSRect { view.bounds }
    public var count: Int { contents.count }

    public var userInterfaceLayoutDirection: NSUserInterfaceLayoutDirection {
        get { explicitLayoutDirection ?? (LoomView.interfaceRightToLeft ? .rightToLeft : .leftToRight) }
        set {
            explicitLayoutDirection = newValue
            view.needsLayout = true
        }
    }

    private var rightToLeft: Bool { userInterfaceLayoutDirection == .rightToLeft }

    func followLayoutDirection() {
        guard laidOutRightToLeft != rightToLeft else { return }
        laidOutRightToLeft = rightToLeft
        paging.reset()
        for i in pages.order { contents[i]?.layer?.removeAnimation(forKey: "position") }
        settle(to: selectedIndex, animated: false)
    }

    public func content(at index: Int) -> NSView? {
        guard contents.indices.contains(index) else { return nil }
        return contents[index]
    }

    public func setContent(_ content: NSView?, at index: Int) {
        guard hostsContent, contents.indices.contains(index) else { return }
        let previous = contents[index]
        guard previous !== content else { return }
        contents[index] = content
        pages.replaceContent(at: index)
        if let content {
            content.removeFromSuperview()
            let placement = pages.placement(of: index)
            content.frame = placement == .page ? pageFrame(index) : NSRect(origin: .zero, size: bounds.size)
            content.alphaValue = LoomSectionsPlan.contentAlpha(isParked: placement == .parked)
            if let running = previous?.layer?.animation(forKey: "position"),
               LoomSectionsPlan.shouldPreserveRunningAnimation(isDetached: placement == .detached, hasRunningAnimation: true),
               let layer = content.layer {
                layer.add(running, forKey: "position")
            }
        }
        if pages.isAttached(index) { render() }
    }

    public func isAttached(_ index: Int) -> Bool { pages.isAttached(index) }

    private func slot(_ name: String) -> LoomNativeControl? {
        guard let index = pages.index(ofSlot: name), let content = contents[index] else { return nil }
        return LoomSectionSlot(content)
    }

    private func render() {
        let slots = pages.order.compactMap { contents[$0] == nil ? nil : pages.slot($0) }
        guard slots != renderedSlots else { return }
        renderedSlots = slots
        let mounted = Set(view.subviews.map(ObjectIdentifier.init))
        view.runtime.set("view", .record(["pages": .list(slots.map { .record(["slot": .string($0)]) })]))
        view.updateNow()
        let stack = pages.order.compactMap { contents[$0] }.filter { $0.superview === view }
        for mount in SectionPages.mounts(stack.map { mounted.contains(ObjectIdentifier($0)) }) {
            view.addSubview(stack[mount.page], positioned: .below, relativeTo: stack[mount.above])
        }
    }

    private func hitTest(_ point: NSPoint, _ fallback: () -> NSView?) -> NSView? {
        guard hostsContent, let hit = fallback() else { return fallback() }
        guard let index = page(containing: hit), index != selectedIndex else { return hit }
        let local = view.superview.map { view.convert(point, from: $0) } ?? point
        if let selected = contents[selectedIndex], selected.superview === view, let inner = selected.hitTest(local) { return inner }
        return view
    }

    private func page(containing hit: NSView) -> Int? {
        var current: NSView? = hit
        while let candidate = current, candidate !== view {
            if candidate.superview === view { return pages.order.first { contents[$0] === candidate } }
            current = candidate.superview
        }
        return nil
    }

    private func accessibilityChildren() -> [Any] {
        let shown = pages.order.compactMap { index -> NSView? in
            guard let content = contents[index], content.superview === view, !hostsContent || index == selectedIndex else { return nil }
            return content
        }
        return NSAccessibility.unignoredChildren(from: view.subviews.filter { subview in shown.contains { $0 === subview } })
    }

    private func windowWillChange() {
        if let monitor {
            NSEvent.removeMonitor(monitor)
            self.monitor = nil
        }
        let interrupted = paging.isPaging
        paging.reset()
        if interrupted { settle(to: selectedIndex, animated: false) }
    }

    private func windowDidChange() {
        guard !routesWheelExternally, view.window != nil, monitor == nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { [weak self] event in
            guard let self, event.window === self.view.window else { return event }
            return self.handleScrollEvent(event) ? nil : event
        }
    }

    private func pageFrame(_ index: Int) -> NSRect {
        pages.frame(of: index, size: bounds.size, rightToLeft: rightToLeft)
    }

    private func layoutPages() {
        for index in pages.order where pages.placement(of: index) == .page {
            guard let content = contents[index] else { continue }
            content.alphaValue = 1
            let frame = pageFrame(index)
            if content.frame != frame { content.frame = frame }
        }
    }

    public func cancelPaging() {
        paging.reset()
        catchSettle()
        settle(to: selectedIndex, animated: false)
    }

    public func reset(count: Int, selected: Int) {
        pages.interrupt()
        paging.reset()
        pages.center()
        for i in pages.order { detach(i) }
        pages.restart(count: count, selected: selected)
        contents = Array(repeating: nil, count: pages.count)
        attach(selectedIndex)
    }

    private func attach(_ index: Int, parked: Bool = false) {
        guard !pages.isAttached(index) else { return }
        preparePage?(index)
        if let content = contents[index] {
            content.frame = parked ? bounds : pageFrame(index)
            content.alphaValue = parked ? 0 : 1
        }
        pages.attach(index, parked: parked)
        render()
    }

    private func detach(_ index: Int) {
        guard pages.isAttached(index) else { return }
        pages.detach(index)
        contents[index]?.layer?.removeAnimation(forKey: "position")
        render()
        onPageDetach?(index)
    }

    public func select(_ index: Int, animated: Bool) {
        guard contents.indices.contains(index), index != selectedIndex else { return }
        paging.reset()
        catchSettle()
        for i in pages.others where i != index { detach(i) }
        attach(index)
        settle(to: index, animated: animated)
    }

    private func catchSettle() {
        let settling = contents[selectedIndex]?.layer.flatMap { $0.animation(forKey: "position") == nil ? nil : $0.presentation() }
        pages.catchSettle(at: settling?.frame.minX, rightToLeft: rightToLeft)
        for i in pages.order { contents[i]?.layer?.removeAnimation(forKey: "position") }
        for i in pages.distant { detach(i) }
        layoutPages()
    }

    private static func spring(from: Any, to: Any, delegate: CAAnimationDelegate?) -> CASpringAnimation {
        let a = CASpringAnimation(keyPath: "position")
        a.mass = 3
        a.stiffness = 1000
        a.damping = 500
        a.initialVelocity = 0
        a.duration = 0.5
        a.timingFunction = CAMediaTimingFunction(name: .linear)
        a.fromValue = from
        a.toValue = to
        a.isRemovedOnCompletion = true
        a.fillMode = .forwards
        a.speed = Float(a.duration / settleDuration)
        a.delegate = delegate
        return a
    }

    private func move(_ index: Int, completion: ((Bool) -> Void)? = nil) {
        guard let content = contents[index] else { return }
        let origin = pageFrame(index).origin
        var from = content.frame.origin
        if let layer = content.layer, layer.animation(forKey: "position") != nil, let p = layer.presentation() { from = p.frame.origin }
        content.layer?.removeAnimation(forKey: "position")
        content.setFrameOrigin(origin)
        guard from != origin, let layer = content.layer else { completion?(true); return }
        let delegate = completion.map(LoomAnimationCompletion.init)
        layer.add(LoomSections.spring(from: NSValue(point: from), to: NSValue(point: origin), delegate: delegate), forKey: "position")
    }

    private func settle(to target: Int, animated: Bool) {
        let current = pages.beginSettle()
        layoutPages()
        if pages.select(target) {
            attach(target)
            onSelect?(target)
        }
        pages.center()
        onPosition?(CGFloat(target), animated)
        guard animated else {
            layoutPages()
            finishSettle()
            return
        }
        let finish: (Bool) -> Void = { [weak self] _ in
            guard let self, self.pages.generation == current else { return }
            self.finishSettle()
        }
        CATransaction.begin()
        if contents[target] == nil { CATransaction.setCompletionBlock { finish(true) } }
        for i in pages.order where i != target { move(i) }
        move(target, completion: finish)
        CATransaction.commit()
    }

    private func finishSettle() {
        for i in pages.others { detach(i) }
    }

    private func canBeginPaging(towards delta: CGFloat, at point: NSPoint) -> Bool {
        guard let window = view.window, pages.neighbor(towards: delta) != nil else { return false }
        let p = view.convert(routesWheelExternally ? point : window.mouseLocationOutsideOfEventStream, from: nil)
        guard bounds.contains(p) else { return false }
        return canPage?(p) ?? true
    }

    @discardableResult
    public func handleScrollEvent(_ event: NSEvent) -> Bool {
        let sign: CGFloat = rightToLeft ? -1 : 1
        let (consumed, step) = paging.handle(event, inverted: LoomView.isScrollInverted) { canBeginPaging(towards: $0 * sign, at: event.locationInWindow) }
        switch step {
        case .none: break
        case let .begin(delta):
            catchSettle()
            track(delta * sign)
        case let .track(delta): track(delta * sign)
        case .cancel: settle(to: selectedIndex, animated: true)
        case let .release(velocity):
            let target = pages.target(width: bounds.width, velocity: velocity * sign)
            if target != selectedIndex, let requestSelection {
                requestSelection(target)
            } else {
                settle(to: target, animated: true)
            }
        }
        return consumed
    }

    private func track(_ delta: CGFloat) {
        let width = bounds.width
        guard width > 0 else { return }
        if let neighbor = pages.track(delta, width: width) {
            attach(neighbor, parked: true)
            return
        }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layoutPages()
        CATransaction.commit()
        onPosition?(pages.position(width: width), false)
    }
}
