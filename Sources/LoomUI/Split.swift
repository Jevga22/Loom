import AppKit
import LoomCore
import LoomLayoutPlans

public enum LoomSplitState: Int {
    case none = -1
    case single = 0
    case dual = 1
    case triple = 2
    case minimisize = 3
}

public enum LoomSplitSidebarSide: String {
    case leading
    case trailing

    public func isRight(in direction: NSUserInterfaceLayoutDirection) -> Bool {
        (self == .trailing) != (direction == .rightToLeft)
    }
}

public struct LoomSplitProportion: Equatable {
    public var min: CGFloat
    public var max: CGFloat

    public init(min: CGFloat, max: CGFloat) {
        self.min = min
        self.max = max
    }

    var accepts: Bool { min != 0 || max != 0 }
}

public protocol LoomSplitPane: AnyObject {
    var splitPaneSlot: LoomSplitSlot { get }
    var splitPaneIsLoaded: Bool { get }
    var splitPaneInsets: NSEdgeInsets { get }
    func splitPanePrepare(frame: NSRect)
    func splitPaneSetSlot(leading: CGFloat, trailing: CGFloat)
    func splitPaneSetSlot(leading: CGFloat, trailing: CGFloat, relayout: Bool)
    func splitPaneWillAppear(_ animated: Bool)
    func splitPaneDidAppear(_ animated: Bool)
    func splitPaneWillDisappear(_ animated: Bool)
    func splitPaneDidDisappear(_ animated: Bool)
    func splitPaneSetOverlayMode(_ overlay: Bool)
    func splitPaneDismissOverlay()
}

public extension LoomSplitPane {
    var splitPaneView: NSView { splitPaneSlot.view }
    var splitPaneIsLoaded: Bool { true }
    var splitPaneInsets: NSEdgeInsets { NSEdgeInsets() }
    func splitPanePrepare(frame: NSRect) {}
    func splitPaneSetSlot(leading: CGFloat, trailing: CGFloat) {}
    func splitPaneSetSlot(leading: CGFloat, trailing: CGFloat, relayout: Bool) {
        splitPaneSetSlot(leading: leading, trailing: trailing)
    }
    func splitPaneWillAppear(_ animated: Bool) {}
    func splitPaneDidAppear(_ animated: Bool) {}
    func splitPaneWillDisappear(_ animated: Bool) {}
    func splitPaneDidDisappear(_ animated: Bool) {}
    func splitPaneSetOverlayMode(_ overlay: Bool) {}
    func splitPaneDismissOverlay() {}
}

public protocol LoomSplitTrailingOwner: AnyObject {
    var splitOwnerIsCovered: Bool { get }
    var splitOwnerNavigationMinY: CGFloat { get }
    func splitTrailingHost(reservedWidth: CGFloat?) -> LoomView?
}

public protocol LoomSplitDelegate: AnyObject {
    func splitViewDidNeedSwapToLayout(state: LoomSplitState)
    func splitViewIsCanMinimisize() -> Bool
    func splitViewShouldResize(at point: NSPoint)
    func splitResizeCursor(at point: NSPoint) -> NSCursor?
    func splitViewDidEndResize()
}

public extension LoomSplitDelegate {
    func splitViewIsCanMinimisize() -> Bool { false }
    func splitViewShouldResize(at point: NSPoint) {}
    func splitResizeCursor(at point: NSPoint) -> NSCursor? { nil }
    func splitViewDidEndResize() {}
}

private struct LoomSplitBezier {
    let ax, bx, cx, ay, by, cy: Float

    init(_ p1x: Float, _ p1y: Float, _ p2x: Float, _ p2y: Float) {
        cx = 3 * p1x
        bx = 3 * (p2x - p1x) - cx
        ax = 1 - cx - bx
        cy = 3 * p1y
        by = 3 * (p2y - p1y) - cy
        ay = 1 - cy - by
    }

    func sampleX(_ t: Float) -> Float { ((ax * t + bx) * t + cx) * t }
    func sampleY(_ t: Float) -> Float { ((ay * t + by) * t + cy) * t }
    func derivativeX(_ t: Float) -> Float { (3 * ax * t + 2 * bx) * t + cx }

    func solveX(_ x: Float, _ epsilon: Float) -> Float {
        var t2 = x
        for _ in 0 ..< 8 {
            t2 = x
            let x2 = sampleX(t2) - x
            if abs(x2) < epsilon { return t2 }
            let d2 = derivativeX(t2)
            if abs(d2) < 1e-6 { break }
            t2 = t2 - x2 / d2
        }
        var t0: Float = 0
        var t1: Float = 1
        t2 = x
        if t2 < t0 { return t0 }
        if t2 > t1 { return t1 }
        while t0 < t1 {
            let x2 = sampleX(t2)
            if abs(x2 - x) < epsilon { return t2 }
            if x > x2 { t0 = t2 } else { t1 = t2 }
            t2 = (t1 - t0) * 0.5 + t0
        }
        return t2
    }

    func solve(_ x: Float, duration: Float) -> Float { sampleY(solveX(x, 1 / (1000 * duration))) }

    init(_ metrics: LoomRecord, _ name: String) {
        guard let curve = metrics[name]?.asList, curve.count == 4,
              let x = curve[0].asFiniteDouble, let y = curve[1].asFiniteDouble,
              let u = curve[2].asFiniteDouble, let v = curve[3].asFiniteDouble else {
            preconditionFailure("Invalid split motion curve \(name)")
        }
        self.init(Float(x), Float(y), Float(u), Float(v))
    }
}

private final class LoomSplitTween {
    let from: CGFloat
    let to: CGFloat
    let duration: Double
    let start: CFTimeInterval
    let curve: LoomSplitBezier
    let update: (CGFloat) -> Void
    let completion: () -> Void
    var completed = false

    init(duration: Double, from: CGFloat, to: CGFloat, curve: LoomSplitBezier, start: CFTimeInterval, update: @escaping (CGFloat) -> Void, completion: @escaping () -> Void) {
        self.duration = duration
        self.from = from
        self.to = to
        self.curve = curve
        self.start = start
        self.update = update
        self.completion = completion
        update(from)
    }

    func step(_ now: CFTimeInterval) {
        guard !completed else { return }
        let t = Swift.max(0, Swift.min(1, Swift.min(now - start, duration) / duration))
        let solved = curve.solve(Float(t), duration: Float(duration))
        update(from * CGFloat(1 - solved) + to * CGFloat(solved))
        if abs(t - 1) < Double.ulpOfOne {
            completed = true
            completion()
        }
    }
}


public final class LoomSplitSlot: LoomHostFramedControl {
    public let view: NSView

    public init(_ view: NSView) {
        self.view = view
    }

    public func update(_ element: Element, theme: LoomTheme, animated: Bool) {}
}

private final class LoomSplitSlotSource {
    weak var split: LoomSplit?
}

final class LoomSplitTicker {
    static let shared = LoomSplitTicker()
    private var splits: [Weak] = []
    private var clock: LoomFrameClock?
    private var stop: (() -> Void)?

    private struct Weak {
        weak var split: LoomSplit?
    }

    var isRunning: Bool { stop != nil }

    func add(_ split: LoomSplit) {
        if !split.tickerRegistered {
            split.tickerRegistered = true
            splits.append(Weak(split: split))
        }
        if stop == nil || clock?.view?.frameWindow == nil {
            attach(to: split)
        }
    }

    func finished(_ split: LoomSplit) {
        guard split.tickerRegistered else { return }
        split.tickerRegistered = false
        splits.removeAll { $0.split === split || $0.split == nil }
        if splits.isEmpty {
            detach()
        } else if clock?.view === split.view, let next = splits.first?.split {
            attach(to: next)
        }
    }

    func refresh() {
        clock?.refresh()
    }

    private func detach() {
        stop?()
        stop = nil
        clock = nil
    }

    private func attach(to split: LoomSplit) {
        detach()
        let clock = LoomFrameClock(view: split.view)
        self.clock = clock
        stop = clock.add(maxFps: 0) { [weak self] _ in
            self?.tick()
        }
    }

    private func tick() {
        let current = splits
        for entry in current {
            entry.split?.stepAnimations()
        }
        splits.removeAll { $0.split == nil }
        if splits.isEmpty {
            detach()
        } else if clock?.view == nil, let next = splits.first?.split {
            attach(to: next)
        }
    }
}

public final class LoomSplit {
    private final class Entry {
        weak var pane: LoomSplitPane?
        var proportion: LoomSplitProportion
        let slot: String
        var rect: NSRect

        init(pane: LoomSplitPane, proportion: LoomSplitProportion, slot: String) {
            self.pane = pane
            self.proportion = proportion
            self.slot = slot
            rect = pane.splitPaneView.frame
        }
    }

    private struct WeakPane {
        weak var pane: LoomSplitPane?
    }

    private struct WeakLiveResizeView {
        weak var view: LoomView?
    }

    private struct SidebarAccessory {
        weak var pane: LoomSplitPane?
        let side: LoomSplitSidebarSide
        let collapsedWidth: CGFloat
    }

    private struct TrailingRequest {
        let pane: LoomSplitPane?
        let width: CGFloat
        let minimumLeadingWidth: CGFloat
        let animated: Bool
        let overlayWhenNarrow: Bool
        let replacementIsPop: Bool
        weak var owner: LoomSplitTrailingOwner?
    }

    public let view: LoomView
    public weak var delegate: LoomSplitDelegate?
    public var mustMinimisize = false
    public private(set) var isAutoMinimisize = false
    public var canChangeState = true

    public var sidebarSide: LoomSplitSidebarSide = .leading {
        didSet {
            if oldValue != sidebarSide { needsLayout = true }
        }
    }

    private var sidebarOnRightSide: Bool { sidebarSide.isRight(in: userInterfaceLayoutDirection) }
    private var explicitLayoutDirection: NSUserInterfaceLayoutDirection?
    public var userInterfaceLayoutDirection: NSUserInterfaceLayoutDirection {
        get { explicitLayoutDirection ?? (LoomView.interfaceRightToLeft ? .rightToLeft : .leftToRight) }
        set {
            explicitLayoutDirection = newValue
            needsLayout = true
        }
    }

    public var collapseToSingle = false {
        didSet {
            if oldValue != collapseToSingle {
                needsLayout = true
            }
        }
    }

    public var backgroundColor: CGColor = .clear {
        didSet {
            view.layer?.backgroundColor = backgroundColor
        }
    }

    public var wallpaper: LoomWallpaperMode? {
        get { view.theme.wallpaper }
        set {
            if view.theme.wallpaper != newValue { view.theme.wallpaper = newValue }
            render()
        }
    }

    public var wallpaperPhase = 0 {
        didSet { if oldValue != wallpaperPhase { render() } }
    }

    public var wallpaperInverted = false {
        didSet { if oldValue != wallpaperInverted { render() } }
    }

    public var state: LoomSplitState = .none {
        didSet {
            if state != oldValue {
                delegate?.splitViewDidNeedSwapToLayout(state: state)
            }
            let active = state == .dual || state == .minimisize
            if active != handleActive {
                handleActive = active
                render()
            }
        }
    }

    public var frame: NSRect {
        get { view.frame }
        set { view.frame = newValue }
    }

    public var bounds: NSRect { view.bounds }

    public var needsLayout: Bool {
        get { view.needsLayout }
        set {
            if newValue { laidOutForFrame = false }
            view.needsLayout = newValue
        }
    }

    private var laidOutForFrame = false

    public var isHidden: Bool {
        get { view.isHidden }
        set { view.isHidden = newValue }
    }

    public func setFrameSize(_ newSize: NSSize) {
        view.setFrameSize(NSSize(width: Swift.max(0, newSize.width), height: Swift.max(0, newSize.height)))
    }

    public func layoutSubtreeIfNeeded() {
        view.layoutSubtreeIfNeeded()
    }

    private var window: NSWindow? { view.window }
    private var inLiveResize: Bool { view.inLiveResize }

    private var entries: [Entry] = []
    private var mounted: [Entry] = []
    private var slotCount = 0
    private var fixedPanes: [WeakPane] = []
    private var sidebarAccessory: SidebarAccessory?
    private var dualProportion: LoomSplitProportion?
    private var tripleProportion: LoomSplitProportion?
    private var forceNotice = false
    private var handleActive = false
    private(set) var handleFrame: NSRect = .zero
    private var documentHandle: NSRect = .zero
    var isHandleActive: Bool { handleActive }
    private var handleDown = false
    private var dragOrigin: NSPoint = .zero
    private var dragStart: NSPoint = .zero
    private var acceptAllDrags = false
    private var handleLiveResize: [WeakLiveResizeView]?

    private var trailingPane: LoomSplitPane?
    private var trailingHiding: LoomSplitPane?
    private var trailingOutgoing: LoomSplitPane?
    private weak var trailingOwner: LoomSplitTrailingOwner?
    private var trailingWidth: CGFloat = 0
    private var trailingMinimumLeadingWidth: CGFloat = 0
    private var trailingOverlayWhenNarrow = false
    private var trailingAnimatesChange = false
    private var trailingSuspended = false
    private var trailingTarget: CGFloat = 0
    private var trailingShown: CGFloat = 0
    private var trailingReplacementIsPop = false
    private var trailingReplacementProgress: CGFloat = 1
    private var trailingQueued: TrailingRequest?
    private var lastPaneAvailableWidth: CGFloat = 0
    private var lastPaneMaxX: CGFloat = 0
    private var lastTrailingOccupied: CGFloat = 0
    private weak var lastLayoutPane: LoomSplitPane?
    private var lastLayoutLeading: CGFloat = 0
    private var lastLayoutOverlay = false
    private var inLayout = false
    private let trailingContainer = NSView(frame: .zero)
    private var trailingSlot: NSRect?
    private(set) var backdropFrame: NSRect?
    private(set) var backdropOpacity: CGFloat = 0
    private var showTween: LoomSplitTween?
    private var replacementTween: LoomSplitTween?

    var clockNow: (() -> CFTimeInterval)?

    public init(frame frameRect: NSRect) {
        let source = LoomSplitSlotSource()
        view = LoomView(document: LoomPlans.split, frame: frameRect, media: { element, _ in source.split?.slot(element.style.image) }, trust: .app)
        source.split = self
        view.wantsLayer = true
        view.backgroundToken = "clear"
        view.layer?.masksToBounds = false
        view.autoresizesSubviews = false
        view.autoresizingMask = [.width, .height]
        view.userInterfaceLayoutDirection = .leftToRight
        view.acceptsFocus = false
        view.nativesFollowPaintOrder = true
        view.onHostLayout = { [weak self] in
            guard let self else { return }
            if self.laidOutForFrame {
                self.laidOutForFrame = false
                return
            }
            self.layout()
        }
        view.onFrameSizeChange = { [weak self] _, _ in
            guard let self else { return }
            self.layout()
            self.laidOutForFrame = true
        }
        view.onEmit = { [weak self] name, arguments in self?.handle(name, arguments) }
        view.pointerCursor = { [weak self] point in self?.hoverCursor(at: point) }
        view.firstMouse = { [weak self] event in self?.acceptsFirstMouse(for: event) ?? false }
        view.hostAccessibilityChildren = { [weak self] fallback in self?.accessibilityChildren() ?? fallback() }
        view.onWindowChange = { [weak self] change in
            guard case .attachment = change, self?.isAnimating == true else { return }
            LoomSplitTicker.shared.refresh()
        }
        trailingContainer.wantsLayer = true
        trailingContainer.layer?.cornerRadius = metrics.dimension("corner")
        if #available(macOS 10.15, *) {
            trailingContainer.layer?.cornerCurve = .continuous
        }
        trailingContainer.layer?.masksToBounds = true
        trailingContainer.autoresizingMask = [.minXMargin, .height]
        LoomView.liveSplits.insert(self)
    }

    public static func owning(_ pane: LoomSplitPane) -> LoomSplit? {
        guard pane.splitPaneIsLoaded, let host = pane.splitPaneView.superview, let split = hosting(host), split.contains(pane: pane) else { return nil }
        return split
    }

    private func accessibilityChildren() -> [Any]? {
        let panes = entries.compactMap { entry -> NSView? in
            guard let pane = entry.pane, pane.splitPaneIsLoaded else { return nil }
            let paneView = pane.splitPaneView
            return paneView.superview === view ? paneView : nil
        }
        let rest = view.subviews.filter { subview in !panes.contains { $0 === subview } }
        return NSAccessibility.unignoredChildren(from: panes + rest)
    }

    public static func hosting(_ view: NSView) -> LoomSplit? {
        LoomView.liveSplits.live.first { $0.view === view }
    }

    public var panes: [LoomSplitPane] {
        var result = entries.compactMap { $0.pane }
        if let pane = trailingPane ?? trailingHiding, !result.contains(where: { $0 === pane }) { result.append(pane) }
        return result
    }

    public var contentViews: [NSView] {
        var result = mounted.compactMap { $0.pane?.splitPaneView }.filter { $0.superview === view }
        if trailingContainer.superview?.isDescendant(of: view) == true { result.append(contentsOf: trailingContainer.subviews) }
        return result
    }

    private func slot(_ name: String) -> LoomNativeControl? {
        if name == "trailing" { return LoomSplitSlot(trailingContainer) }
        guard let entry = mounted.first(where: { $0.slot == name }), let pane = entry.pane else { return nil }
        return pane.splitPaneSlot
    }

    private var rendersDeferred = false
    private static let backdropCover: CGFloat = 100_000

    private struct DocumentState: Equatable {
        var slots: [String]
        var handle: NSRect?
        var backdropX: CGFloat?
        var backdropAlpha: CGFloat
        var trailing: Bool
        var wallpaper: LoomWallpaperMode?
        var wallpaperPhase: Int
        var wallpaperInverted: Bool
    }

    private var renderedState: DocumentState?

    private func render() {
        guard !rendersDeferred else { return }
        if !handleDown { documentHandle = handleFrame }
        let next = DocumentState(
            slots: mounted.compactMap { $0.pane == nil ? nil : $0.slot },
            handle: handleActive && documentHandle.width > 0 && documentHandle.height > 0 ? documentHandle : nil,
            backdropX: backdropFrame.map { $0.maxX >= bounds.width ? $0.minX : $0.maxX - LoomSplit.backdropCover },
            backdropAlpha: backdropFrame == nil ? 0 : metrics.dimension("scrim") * backdropOpacity,
            trailing: trailingSlot != nil,
            wallpaper: view.theme.wallpaper,
            wallpaperPhase: wallpaperPhase,
            wallpaperInverted: wallpaperInverted)
        if next != renderedState {
            renderedState = next
            view.runtime.set("view", documentValue(next))
            view.updateNow()
        }
        placeSlots()
    }

    private func documentValue(_ state: DocumentState) -> Value {
        var panes: [Value] = []
        panes.reserveCapacity(mounted.count)
        for (index, entry) in mounted.enumerated() where entry.pane != nil {
            panes.append(.record(["slot": .string(entry.slot), "z": .int(-index)]))
        }
        var record: [String: Value] = ["panes": .list(panes), "handle": state.handle.map(rect) ?? .null, "backdrop": .null, "trailing": .bool(state.trailing)]
        if state.wallpaper != nil { record["wallpaper"] = .record(["phase": .int(state.wallpaperPhase), "invert": .bool(state.wallpaperInverted)]) }
        if let x = state.backdropX {
            record["backdrop"] = .record(["x": .double(Double(x)), "cover": .double(Double(LoomSplit.backdropCover)), "alpha": .double(Double(state.backdropAlpha))])
        }
        return .record(record)
    }

    private func placeSlots() {
        for entry in mounted {
            guard let pane = entry.pane, pane.splitPaneIsLoaded else { continue }
            let paneView = pane.splitPaneView
            if paneView.superview === view { place(paneView, entry.rect) }
        }
        if let trailingSlot, trailingContainer.superview?.isDescendant(of: view) == true { place(trailingContainer, trailingSlot) }
    }

    private func rect(_ rect: NSRect) -> Value {
        .list([.double(Double(rect.minX)), .double(Double(rect.minY)), .double(Double(rect.width)), .double(Double(rect.height))])
    }

    private func inTrailing(_ pane: LoomSplitPane) -> Bool {
        guard pane.splitPaneIsLoaded else { return false }
        return pane.splitPaneView.superview === trailingContainer
    }

    private func isFixed(_ pane: LoomSplitPane) -> Bool {
        fixedPanes.contains { $0.pane === pane }
    }

    private func nextSlot() -> String {
        slotCount += 1
        return "pane:\(slotCount)"
    }

    public func add(pane: LoomSplitPane, proportion: LoomSplitProportion) {
        pane.splitPanePrepare(frame: NSRect(x: 0, y: 0, width: proportion.min, height: frame.height))
        let entry = Entry(pane: pane, proportion: proportion, slot: nextSlot())
        mounted.append(entry)
        render()
        pane.splitPaneWillAppear(false)
        entries.append(entry)
        pane.splitPaneDidAppear(false)
    }

    public func insert(pane: LoomSplitPane, proportion: LoomSplitProportion, at index: Int) {
        let insets = pane.splitPaneInsets
        pane.splitPanePrepare(frame: NSRect(x: insets.left, y: insets.top, width: Swift.max(0, proportion.min - insets.left - insets.right), height: Swift.max(0, frame.height - insets.top - insets.bottom)))
        let clamped = Swift.max(0, Swift.min(index, entries.count))
        let entry = Entry(pane: pane, proportion: proportion, slot: nextSlot())
        if clamped < entries.count, let at = mounted.firstIndex(where: { $0 === entries[clamped] }) {
            mounted.insert(entry, at: at)
        } else {
            mounted.append(entry)
        }
        render()
        pane.splitPaneWillAppear(false)
        entries.insert(entry, at: clamped)
        pane.splitPaneDidAppear(false)
        needsLayout = true
    }

    public func remove(pane: LoomSplitPane) {
        if sidebarAccessory?.pane === pane {
            sidebarAccessory = nil
        }
        pane.splitPaneWillDisappear(false)
        if let index = entries.firstIndex(where: { $0.pane === pane }) {
            let entry = entries[index]
            mounted.removeAll { $0 === entry }
            render()
            entries.remove(at: index)
        }
        pane.splitPaneDidDisappear(false)
        needsLayout = true
    }

    public func contains(pane: LoomSplitPane) -> Bool {
        entries.contains { $0.pane === pane }
    }

    public func setFixed(pane: LoomSplitPane, fixed: Bool) {
        fixedPanes.removeAll { $0.pane == nil || $0.pane === pane }
        if fixed {
            fixedPanes.append(WeakPane(pane: pane))
        }
        needsLayout = true
    }

    public var fixedLeadingWidth: CGFloat {
        fixedWidth(collapsed: state == .minimisize)
    }

    public func setSidebarAccessory(pane: LoomSplitPane, side: LoomSplitSidebarSide, width: CGFloat, collapsedWidth: CGFloat) {
        guard let entry = entries.first(where: { $0.pane === pane }) else { return }
        if !isFixed(pane) {
            setFixed(pane: pane, fixed: true)
        }
        entry.proportion = LoomSplitProportion(min: width, max: width)
        sidebarAccessory = SidebarAccessory(pane: pane, side: side, collapsedWidth: collapsedWidth)
        needsLayout = true
    }

    private func fixedWidth(collapsed: Bool) -> CGFloat {
        var width: CGFloat = 0
        for entry in entries {
            if let pane = entry.pane, isFixed(pane) {
                if collapsed, let accessory = sidebarAccessory, accessory.pane === pane {
                    width += accessory.collapsedWidth
                } else {
                    width += entry.proportion.min
                }
            }
        }
        return width
    }

    private func accessoryWidth(collapsed: Bool) -> CGFloat {
        guard let accessory = sidebarAccessory, let pane = accessory.pane,
              let entry = entries.first(where: { $0.pane === pane }) else { return 0 }
        return collapsed ? accessory.collapsedWidth : entry.proportion.min
    }

    public var fixedPaneCount: Int {
        entries.reduce(0) { count, entry in
            guard let pane = entry.pane, isFixed(pane) else { return count }
            return count + 1
        }
    }

    public func setProportion(_ proportion: LoomSplitProportion, state: LoomSplitState) {
        switch state {
        case .dual: dualProportion = proportion
        case .triple: tripleProportion = proportion
        default: break
        }
    }

    public func updateStartSize(size: NSSize, pane: LoomSplitPane) {
        if let entry = entries.first(where: { $0.pane === pane }) {
            entry.proportion = LoomSplitProportion(min: size.width, max: size.height)
        }
        needsLayout = true
    }

    public func update(_ forceNotice: Bool = false) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.forceNotice = forceNotice
            self.needsLayout = true
        }
    }

    public var layoutTokens: [String: Int] = [:] {
        didSet {
            guard layoutTokens != oldValue else { return }
            planner = LoomLayoutPlan(document: LoomPlans.split, tokens: .record(layoutTokens.mapValues(Value.int)), reusesResults: true)
            metrics = planner.evaluate("style", [])
            trailingContainer.layer?.cornerRadius = metrics.dimension("corner")
            needsLayout = true
        }
    }

    private var planner = LoomLayoutPlan(document: LoomPlans.split, reusesResults: true)
    private lazy var metrics = planner.evaluate("style", [])
    private var trailingLayoutWidth: CGFloat = 0

    private var mode: LoomRecord {
        let dual = dualProportion.flatMap { $0.accepts ? Value.list([.double($0.min), .double($0.max)]) : nil }
        return planner.evaluate("mode", [.double(frame.width - fixedWidth(collapsed: false)), .int(state.rawValue),
            .bool(canChangeState), .bool(mustMinimisize), .bool(collapseToSingle), dual ?? .null, .bool(tripleProportion?.accepts == true)])
    }

    public var nextLayout: LoomSplitState {
        LoomSplitState(rawValue: mode["mode"]!.asInt!)!
    }

    public func needFullsize() {
        mustMinimisize = false
        isAutoMinimisize = false
        let next = nextLayout
        forceNotice = state == next
        state = next
        needsLayout = true
    }

    public func needMinimisize() {
        mustMinimisize = true
        isAutoMinimisize = false
        state = .minimisize
        forceNotice = true
        needsLayout = true
    }

    public func applySidebarSide(_ side: LoomSplitSidebarSide, animated: Bool) {
        guard side != sidebarSide else { return }
        updateSidebarLayout(animated: animated) { sidebarSide = side }
    }

    public func updateSidebarLayout(animated: Bool, _ update: () -> Void) {
        let paneViews = entries.dropLast().compactMap { entry -> NSView? in
            guard let pane = entry.pane, pane.splitPaneIsLoaded else { return nil }
            return pane.splitPaneView
        }
        let positions = paneViews.map { $0.layer?.presentation()?.position ?? $0.layer?.position }
        let singlePane = state == .single ? lastLayoutPane?.splitPaneView.layer : nil
        let singlePosition = singlePane?.presentation()?.position
        let singleOrigin = singlePane?.position
        let oldLeading = lastLayoutLeading
        update()
        layoutSubtreeIfNeeded()
        guard animated, window?.isVisible == true, !inLiveResize,
              !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return }
        for (paneView, previous) in zip(paneViews, positions) {
            if let layer = paneView.layer, let previous, paneView.superview === view {
                animateSidebarPosition(layer, from: previous)
            }
        }
        if state == .single, let layer = singlePane, let origin = singleOrigin, oldLeading != lastLayoutLeading {
            var previous = layer.position
            previous.x += oldLeading - lastLayoutLeading + (singlePosition?.x ?? origin.x) - origin.x
            animateSidebarPosition(layer, from: previous)
        }
    }

    private func animateSidebarPosition(_ layer: CALayer, from previous: CGPoint) {
        guard layer.position != previous else {
            layer.removeAnimation(forKey: "loomSidebarSide")
            return
        }
        let motion = CABasicAnimation(keyPath: "position")
        motion.fromValue = NSValue(point: previous)
        motion.toValue = NSValue(point: layer.position)
        motion.duration = metrics.dimension("slide")
        motion.timingFunction = CAMediaTimingFunction(name: .init(rawValue: metrics.layoutName("sidebarCurve")))
        layer.add(motion, forKey: "loomSidebarSide")
    }

    public func layout() {
        let next = mode
        if let value = next["auto"], !value.isNull { isAutoMinimisize = value.isTruthy }
        if let raw = next["mode"]?.asInt, let newState = LoomSplitState(rawValue: raw), state != newState { state = newState }
        if forceNotice {
            forceNotice = false
            delegate?.splitViewDidNeedSwapToLayout(state: state)
        }

        let sidebar = handleActive ? entries.dropLast().firstIndex { entry in
            guard let pane = entry.pane else { return false }
            return !isFixed(pane)
        } : nil
        let accessory = sidebarAccessory?.pane
        let panes = entries.map { $0.pane }
        let facts = zip(entries, panes).map { entry, pane -> Value in
            guard let pane else { return .null }
            let inset = pane.splitPaneInsets
            return .record(["min": .double(entry.proportion.min), "flex": .bool(entry.proportion.max == .greatestFiniteMagnitude),
                "accessory": .bool(pane === accessory), "t": .double(inset.top), "b": .double(inset.bottom),
                "l": .double(inset.left), "r": .double(inset.right)])
        }
        let collapsed = state == .minimisize
        let layout = planner.evaluate("columns", [.double(frame.width), .double(frame.height), .list(facts),
            sidebar.map(Value.int) ?? .null, .bool(sidebarOnRightSide), accessory == nil ? .null : .double(accessoryWidth(collapsed: collapsed)),
            .bool(sidebarAccessory?.side.isRight(in: userInterfaceLayoutDirection) == true), .bool(collapsed)])
        guard let frames = layout["frames"]?.asList, frames.count == panes.count else { return }
        inLayout = true
        lastLayoutPane = nil
        defer { inLayout = false }
        var reserved: CGFloat = 0
        var overlay = false
        for (index, pane) in panes.enumerated() {
            guard let pane, pane !== accessory else { continue }
            let paneView = pane.splitPaneView
            let rect = LoomRecord(["rect": frames[index]]).frame("rect")
            if index == panes.count - 1 {
                lastPaneAvailableWidth = layout.dimension("available")
                let trailing = planner.evaluate("trailing", [.double(lastPaneAvailableWidth), .double(trailingWidth),
                    .double(trailingMinimumLeadingWidth), .bool(trailingOverlayWhenNarrow), .bool(!trailingSuspended && trailingPane != nil),
                    .bool(!trailingSuspended && trailingHiding != nil)])
                overlay = trailing["overlay"]?.isTruthy == true
                trailingLayoutWidth = trailing.dimension("width")
                updateTrailingShown(target: trailing.dimension("target"))
                reserved = trailingShown
                lastTrailingOccupied = layout.dimension("occupied")
                lastLayoutPane = pane
                lastLayoutLeading = layout.dimension("x")
                lastLayoutOverlay = overlay
                lastPaneMaxX = layout.dimension("end")
                applySlots(pane, reserved: reserved, overlay: overlay, relayout: paneView.frame.size == rect.size)
            } else {
                pane.splitPaneSetSlot(leading: 0, trailing: 0, relayout: paneView.frame.size == rect.size)
            }
            entries[index].rect = rect
        }
        if let accessory, let entry = entries.first(where: { $0.pane === accessory }) {
            let i = accessory.splitPaneInsets
            let plan = planner.evaluate("accessory", [layout["ax"]!, layout["accessoryWidth"]!, .double(frame.height),
                .double(i.left), .double(i.top), .double(i.right), .double(i.bottom)])
            entry.rect = plan.frame("rect")
        }
        layoutBackdrop(overlay: overlay, shown: reserved)
        handleFrame = layout.frame("handle")
        let fused = reserved > 0 && trailingOwner == nil && trailingSlot != nil && trailingContainer.superview?.isDescendant(of: view) == true
            && trailingOutgoing == nil && replacementTween == nil && !trailingSuspended
        rendersDeferred = fused
        render()
        layoutTrailing(reserved: reserved, overlay: overlay)
        if fused {
            rendersDeferred = false
            render()
        }
    }

    private func inHandle(_ point: NSPoint) -> Bool {
        handleActive && handleFrame.contains(point)
    }

    private func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        guard let event else { return false }
        let point = view.convert(event.locationInWindow, from: nil)
        return inHandle(point) || backdropFrame?.contains(point) == true
    }

    private func hoverCursor(at point: NSPoint) -> NSCursor? {
        guard inHandle(point), delegate?.splitViewIsCanMinimisize() == true else { return nil }
        return resizeCursor
    }

    private var resizeCursor: NSCursor {
        let point = sidebarResizePoint(NSPoint(x: handleFrame.midX, y: handleFrame.midY))
        if let cursor = delegate?.splitResizeCursor(at: point) { return cursor }
        if state == .minimisize { return sidebarOnRightSide ? .resizeLeft : .resizeRight }
        return sidebarOnRightSide ? .resizeRight : .resizeLeft
    }

    private func sidebarResizePoint(_ point: NSPoint) -> NSPoint {
        guard sidebarOnRightSide else { return point }
        return NSPoint(x: bounds.maxX - point.x + fixedLeadingWidth - accessoryWidth(collapsed: state == .minimisize), y: point.y)
    }

    private func handle(_ name: String, _ arguments: [Value]) {
        switch name {
        case "dismiss":
            trailingPane?.splitPaneDismissOverlay()
        case "release":
            handleUp()
        case "drag":
            guard arguments.count >= 6 else { return }
            if arguments[0].isTruthy {
                handleUp()
                return
            }
            let grab = NSPoint(x: arguments[2].asFiniteDouble ?? 0, y: arguments[3].asFiniteDouble ?? 0)
            if arguments[1].isTruthy {
                endHandleLiveResize()
                handleDown = true
                dragOrigin = NSPoint(x: handleFrame.minX + grab.x, y: handleFrame.minY + grab.y)
            }
            handleDragged(to: NSPoint(x: dragOrigin.x + (arguments[4].asFiniteDouble ?? 0), y: dragOrigin.y + (arguments[5].asFiniteDouble ?? 0)))
        default:
            break
        }
    }

    private func beginHandleLiveResize() {
        guard handleLiveResize == nil, window?.inLiveResize != true else { return }
        var views: [WeakLiveResizeView] = []
        func collect(_ parent: NSView) {
            for subview in parent.subviews {
                if let loom = subview as? LoomView { views.append(WeakLiveResizeView(view: loom)) }
                collect(subview)
            }
        }
        collect(view)
        handleLiveResize = views
        for entry in views { entry.view?.viewWillStartLiveResize() }
    }

    private func endHandleLiveResize() {
        guard let views = handleLiveResize else { return }
        handleLiveResize = nil
        for entry in views { entry.view?.viewDidEndLiveResize() }
    }

    private func handleDragged(to current: NSPoint) {
        guard handleDown, delegate?.splitViewIsCanMinimisize() == true else { return }
        resizeCursor.set()
        if dragStart == .zero {
            dragStart = current
            acceptAllDrags = false
        }
        let threshold = handleFrame.width / 2
        guard acceptAllDrags || abs(dragStart.x - current.x) > threshold || abs(dragStart.y - current.y) > threshold else { return }
        acceptAllDrags = true
        beginHandleLiveResize()
        let point = sidebarResizePoint(current)
        delegate?.splitViewShouldResize(at: point)
        let expandedAccessoryWidth = accessoryWidth(collapsed: false)
        let collapsedAccessoryWidth = accessoryWidth(collapsed: true)
        let usesReleaseThreshold = sidebarSide == .leading && userInterfaceLayoutDirection == .leftToRight
            && (sidebarAccessory == nil || (sidebarAccessory?.side == .leading && expandedAccessoryWidth == collapsedAccessoryWidth))
        let transitionX = usesReleaseThreshold ? point.x : point.x - Swift.max(expandedAccessoryWidth, collapsedAccessoryWidth)
        let collapse = metrics.dimension("threshold")
        if transitionX <= collapse, state != .minimisize {
            needMinimisize()
        } else if state == .minimisize, transitionX > collapse || (usesReleaseThreshold && transitionX == collapse) {
            needFullsize()
        }
    }

    private func handleUp() {
        guard handleDown else { return }
        handleDown = false
        dragStart = .zero
        acceptAllDrags = false
        delegate?.splitViewDidEndResize()
        endHandleLiveResize()
        render()
    }

    public func setTrailing(pane: LoomSplitPane?, width: CGFloat, minimumLeadingWidth: CGFloat, animated: Bool = false, overlayWhenNarrow: Bool = false, replacementIsPop: Bool = false, owner: LoomSplitTrailingOwner? = nil) {
        if pane == nil, trailingPane == nil, trailingHiding == nil, trailingOutgoing == nil, trailingTarget == 0, trailingShown == 0 {
            return
        }
        if trailingOutgoing != nil {
            trailingQueued = TrailingRequest(pane: pane, width: width, minimumLeadingWidth: minimumLeadingWidth, animated: animated, overlayWhenNarrow: overlayWhenNarrow, replacementIsPop: replacementIsPop, owner: owner)
            return
        }
        if pane == nil, trailingPane != nil, let current = trailingOwner, current.splitOwnerIsCovered, trailingContainer.superview != nil, trailingSlot == nil {
            if !trailingSuspended {
                trailingPane?.splitPaneWillDisappear(animated)
                trailingPane?.splitPaneDidDisappear(animated)
            }
            trailingSuspended = true
            showTween = nil
            trailingShown = 0
            trailingTarget = 0
            needsLayout = true
            return
        }
        let resuming = trailingSuspended && pane != nil
        trailingSuspended = false
        if pane != nil, trailingOwner !== owner {
            _ = trailingOwner?.splitTrailingHost(reservedWidth: nil)
            trailingOwner = owner
        }
        if let current = trailingPane, current !== pane {
            if pane != nil, animated, window != nil, !inLiveResize, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion, inTrailing(current), !current.splitPaneView.visibleRect.isEmpty {
                trailingOutgoing = current
                trailingReplacementIsPop = replacementIsPop
                trailingReplacementProgress = 0
                current.splitPaneWillDisappear(true)
            } else if pane == nil, inTrailing(current) {
                if let hiding = trailingHiding, hiding !== current {
                    removeTrailing(hiding)
                }
                trailingHiding = current
                current.splitPaneWillDisappear(true)
            } else {
                removeTrailing(current)
            }
        }
        if let pane, trailingHiding === pane {
            trailingHiding = nil
            pane.splitPaneWillAppear(true)
            pane.splitPaneDidAppear(true)
        } else if let hiding = trailingHiding, pane != nil {
            removeTrailing(hiding)
        }
        trailingPane = pane
        if resuming, let pane {
            trailingShown = width
            trailingTarget = width
            pane.splitPaneWillAppear(false)
            pane.splitPaneDidAppear(false)
        }
        if pane != nil {
            trailingWidth = width
            trailingMinimumLeadingWidth = minimumLeadingWidth
            trailingOverlayWhenNarrow = overlayWhenNarrow
        }
        trailingAnimatesChange = animated && !resuming && window != nil && !inLiveResize
        needsLayout = true
    }

    public func additionalWidthForTrailing(width: CGFloat, minimumLeadingWidth: CGFloat) -> CGFloat {
        Swift.max(0, width + minimumLeadingWidth - lastPaneAvailableWidth)
    }

    public func canShowTrailing(width: CGFloat, minimumLeadingWidth: CGFloat) -> Bool {
        lastPaneAvailableWidth - width >= minimumLeadingWidth
    }

    private var animationsVisible: Bool {
        if clockNow != nil { return true }
        guard let window else { return false }
        if LoomFrameClock.assumeVisible { return true }
        return window.occlusionState.contains(.visible) && !window.isMiniaturized && !view.isHiddenOrHasHiddenAncestor && !bounds.isEmpty
    }

    private var now: CFTimeInterval { clockNow?() ?? CACurrentMediaTime() }

    var isAnimating: Bool { showTween != nil || replacementTween != nil }
    var tickerRegistered = false

    private func runClock() {
        LoomSplitTicker.shared.add(self)
    }

    func stepAnimations() {
        let time = now
        if let tween = showTween {
            tween.step(time)
        }
        if let tween = replacementTween {
            tween.step(time)
        }
        if !isAnimating {
            LoomSplitTicker.shared.finished(self)
        }
    }

    private func updateTrailingShown(target: CGFloat) {
        let animates = trailingAnimatesChange && !inLiveResize
        trailingAnimatesChange = false
        guard target != trailingTarget else { return }
        trailingTarget = target
        if animates, animationsVisible {
            showTween = LoomSplitTween(duration: metrics.dimension("slide"), from: trailingShown, to: target, curve: LoomSplitBezier(metrics, "slideCurve"), start: now, update: { [weak self] value in
                guard let self else { return }
                self.trailingShown = value
                self.applyTrailingShown()
            }, completion: { [weak self] in
                guard let self else { return }
                self.showTween = nil
                self.needsLayout = true
            })
            runClock()
        } else {
            showTween = nil
            trailingShown = target
        }
    }

    private func applyTrailingShown() {
        guard !inLayout else { return }
        guard !needsLayout, let pane = lastLayoutPane else {
            needsLayout = true
            return
        }
        let reserved = trailingShown
        let overlay = lastLayoutOverlay
        applySlots(pane, reserved: reserved, overlay: overlay, relayout: true)
        layoutBackdrop(overlay: overlay, shown: reserved)
        render()
        layoutTrailing(reserved: reserved, overlay: overlay)
    }

    private var trailingPaneOnLeft: Bool { userInterfaceLayoutDirection == .rightToLeft }

    private func applySlots(_ pane: LoomSplitPane, reserved: CGFloat, overlay: Bool, relayout: Bool) {
        let slots = planner.evaluate("slots", [.double(lastLayoutLeading), .double(lastTrailingOccupied),
            .double(reserved), .bool(overlay), .bool(trailingPaneOnLeft)])
        if !trailingSuspended {
            _ = trailingOwner?.splitTrailingHost(reservedWidth: slots["host"]?.asFiniteDouble.map { CGFloat($0) })
        }
        pane.splitPaneSetSlot(leading: slots.dimension("leading"), trailing: slots.dimension("trailing"), relayout: relayout)
    }

    private func layoutBackdrop(overlay: Bool, shown: CGFloat) {
        guard overlay, shown > 0 else {
            backdropFrame = nil
            return
        }
        let layout = planner.evaluate("backdrop", [.bool(trailingPaneOnLeft), .double(lastLayoutLeading), .double(lastPaneMaxX),
            .double(bounds.width), .double(bounds.height), .double(shown), .double(trailingLayoutWidth)])
        backdropFrame = layout.frame("rect")
        backdropOpacity = layout.dimension("opacity")
    }

    private func dockTrailing(_ rect: NSRect?) {
        guard trailingSlot != rect else { return }
        trailingSlot = rect
        render()
    }

    private func layoutTrailing(reserved: CGFloat, overlay: Bool) {
        guard !trailingSuspended, let pane = trailingPane ?? trailingHiding else { return }
        guard reserved > 0 else {
            replacementTween = nil
            if let outgoing = trailingOutgoing {
                removeTrailing(outgoing)
            }
            removeTrailing(pane)
            finishTrailingReplacement()
            return
        }
        pane.splitPaneSetOverlayMode(overlay)
        let insets = pane.splitPaneInsets
        let host: NSView?
        if !overlay, let owner = trailingOwner, let navigationHost = owner.splitTrailingHost(reservedWidth: reserved + lastTrailingOccupied) {
            host = navigationHost
        } else {
            _ = trailingOwner?.splitTrailingHost(reservedWidth: nil)
            host = nil
        }
        let hostBounds = host?.bounds ?? bounds
        let rect = planner.evaluate("trailingFrame", [.double(lastLayoutLeading), .double(lastPaneMaxX), .double(lastTrailingOccupied),
            .double(reserved), .double(trailingLayoutWidth), .bool(trailingPaneOnLeft), .bool(host == nil), .double(hostBounds.width),
            .double(hostBounds.height), .double(Double(trailingOwner?.splitOwnerNavigationMinY ?? 0)), .double(insets.left), .double(insets.top),
            .double(insets.right), .double(insets.bottom)]).frame("rect")
        let container = trailingContainer
        container.autoresizingMask = host == nil ? [] : trailingPaneOnLeft ? [.maxXMargin, .height] : [.minXMargin, .height]
        if let host {
            dockTrailing(nil)
            let current = container.frame
            if current.size == rect.size {
                if current.origin != rect.origin { container.setFrameOrigin(rect.origin) }
            } else {
                container.frame = rect
            }
            if container.superview !== host {
                container.removeFromSuperview()
                host.addSubview(container)
            }
        } else {
            dockTrailing(rect)
        }
        if !pane.splitPaneIsLoaded {
            pane.splitPanePrepare(frame: rect)
        }
        let paneView = pane.splitPaneView
        if paneView.superview !== container {
            paneView.frame = container.bounds
            pane.splitPaneWillAppear(false)
            container.addSubview(paneView)
            pane.splitPaneDidAppear(false)
        }
        layoutTrailingReplacement()
        if let outgoing = trailingOutgoing, replacementTween == nil {
            container.addSubview(trailingReplacementIsPop ? outgoing.splitPaneView : paneView, positioned: .above, relativeTo: nil)
            paneView.layoutSubtreeIfNeeded()
            if animationsVisible {
                replacementTween = LoomSplitTween(duration: metrics.dimension("replace"), from: 0, to: 1, curve: LoomSplitBezier(metrics, "replaceCurve"), start: now, update: { [weak self] progress in
                    guard let self else { return }
                    self.trailingReplacementProgress = progress
                    self.layoutTrailingReplacement()
                }, completion: { [weak self] in
                    self?.finishTrailingReplacement()
                })
                runClock()
            } else {
                finishTrailingReplacement()
            }
        }
    }

    private func layoutTrailingReplacement() {
        guard let pane = trailingPane ?? trailingHiding else { return }
        let container = trailingContainer
        let bounds = container.bounds
        let width = trailingPaneOnLeft ? -container.bounds.width : container.bounds.width
        let positions = planner.evaluate("replacement", [.double(trailingReplacementProgress), .double(width),
            .bool(trailingReplacementIsPop), .bool(trailingOutgoing != nil)])
        if inTrailing(pane) {
            place(pane.splitPaneView, bounds.offsetBy(dx: positions.dimension("incoming"), dy: 0))
        }
        if let outgoing = trailingOutgoing, inTrailing(outgoing) {
            place(outgoing.splitPaneView, bounds.offsetBy(dx: positions.dimension("outgoing"), dy: 0))
        }
    }

    private func place(_ paneView: NSView, _ rect: NSRect) {
        let current = paneView.frame
        if current.size == rect.size {
            if current.origin != rect.origin {
                paneView.setFrameOrigin(rect.origin)
            }
        } else {
            paneView.frame = rect
        }
    }

    private func finishTrailingReplacement() {
        replacementTween = nil
        trailingReplacementProgress = 1
        if let outgoing = trailingOutgoing {
            removeTrailing(outgoing)
        }
        layoutTrailingReplacement()
        if let request = trailingQueued {
            trailingQueued = nil
            setTrailing(pane: request.pane, width: request.width, minimumLeadingWidth: request.minimumLeadingWidth, animated: request.animated, overlayWhenNarrow: request.overlayWhenNarrow, replacementIsPop: request.replacementIsPop, owner: request.owner)
        }
    }

    private func removeTrailing(_ pane: LoomSplitPane) {
        let wasHiding = trailingHiding === pane
        let wasOutgoing = trailingOutgoing === pane
        if wasOutgoing { trailingOutgoing = nil }
        if wasHiding { trailingHiding = nil }
        guard inTrailing(pane) else { return }
        if !wasHiding && !wasOutgoing {
            pane.splitPaneWillDisappear(false)
        }
        pane.splitPaneView.removeFromSuperview()
        pane.splitPaneDidDisappear(wasHiding || wasOutgoing)
        if trailingContainer.subviews.isEmpty {
            if trailingSlot != nil {
                dockTrailing(nil)
            } else {
                trailingContainer.removeFromSuperview()
            }
        }
    }
}

#if DEBUG
extension LoomSplitSidebarSide {
    public init(document: Document?) {
        self = document?.meta["layout"]?.asString.flatMap(Self.init(rawValue:)) ?? .leading
    }
}
#endif
