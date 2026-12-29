import CLoomBridge
import CLoomHost
import Foundation
import LoomCore

struct HostWheel {
    var dx = 0.0
    var dy = 0.0
    var precise = true
    var momentum: LoomEventPhase = []
    var touches: Bool { precise && momentum.isEmpty }
}

struct GlideOwner {
    enum Kind { case screen, host, page }

    static let host = GlideOwner(kind: .host), page = GlideOwner(kind: .page)

    let kind: Kind
    private(set) weak var screen: Screen?
    var last: CGPoint?
}

struct WheelPath {
    private struct Step { weak var screen: Screen? }

    weak var taker: Screen?
    weak var owner: Element?
    var holdsRust = false

    private var steps: [Step] = []
    private(set) var last: (point: CGPoint, time: Double)?

    var capturesScroll: Bool { owner != nil || holdsRust || taker?.wheelPath.capturesScroll == true }

    var screens: [Screen] {
        get { steps.compactMap(\.screen) }
        set { steps = newValue.map { Step(screen: $0) } }
    }

    func continues(at p: CGPoint, _ time: Double, within timeout: Double) -> Bool {
        last.map { ($0.point == p || capturesScroll) && time - $0.time <= timeout } == true
    }

    mutating func follow(_ p: CGPoint, _ time: Double, within timeout: Double) {
        if !continues(at: p, time, within: timeout) { self = WheelPath() }
        last = (p, time)
    }
}

struct PageSwipe {
    private(set) weak var pager: Element?
    let width: CGFloat
    var state = LoomPagingState()
    var cancel: () -> Void = {}
    init(_ pager: Element, width: CGFloat) { (self.pager, self.width, state.selectedAtStart) = (pager, width, pager.selectedPage) }
}

extension Screen {
    var holdsPagingAxis: Bool {
        let now = clock.now
        return scrollRouter.isLocked(at: max(now, scrollRouter.lastEventTime ?? now))
    }

    public func cancelScroll() {
        Self.touchedScroll = nil
        endScrollGesture(.cancelled)
        scrollRouter.reset()
        endRustWheel(16)
        endGlide()
        endLiveScroll()
        painter.swipes.lift(cancelled: true)
        for id in Array(pageSwipes.keys) { settlePage(id, cancelled: true) }
        for child in nested.values { child.cancelScroll() }
    }

    func stretchEdge(_ p: CGPoint, by delta: Double, vertical: Bool) {
        if glideOwner == nil, let target = wheelPath.screens.last ?? child(p) {
            return target.stretchEdge(target.local(p), by: delta, vertical: vertical)
        }
        _ = stretchRustPage(p, by: delta, vertical: vertical)
    }

    func liftScroll(velocity: CGPoint = .zero) -> Bool {
        var lifted = endRustWheel(8, velocity: velocity)
        for child in nested.values where child.lift() { lifted = true }
        let pages = Array(pageSwipes.keys), still = glideOwner != nil && reducesMotion
        for id in pages { settlePage(id) }
        scrollRouter.reset()
        if still { glideOwner = nil }
        return lifted || still || !pages.isEmpty
    }

    var glideTarget: (element: Element, offset: CGFloat)? {
        #if LOOM_PORTABLE && !os(Android)
        if glideOwner?.kind == .page { return hostedPage?.glideTarget }
        #endif
        return nil
    }

    public func glide(_ p: CGPoint, dx: Double, dy: Double) -> Bool {
        guard dx != 0 || dy != 0 else { endGlide(); return false }
        announce(.wheel(dx: dx, dy: dy, precise: true, momentum: true), at: p)
        guard moveGlide(p, dx: dx, dy: dy) else { glideOwner = nil; return false }
        let started = glideOwner?.last == nil
        glideOwner?.last = p
        if started, let e = glideTarget?.element { glideStarted(e) }
        return true
    }

    func passesToHost(_ p: CGPoint, _ wheel: HostWheel) -> Bool {
        guard pageSwipes.isEmpty, hostWheel?(p, wheel) == true else { return false }
        glideOwner = wheel.precise ? .host : nil
        return true
    }

    func holdsWheel(_ child: Screen, at p: CGPoint) -> Bool {
        wheelPath.continues(at: p, clock.now, within: scrollRouter.gestureTimeout) && wheelPath.screens.contains { $0 === child }
    }

    func followsWheel(at p: CGPoint) -> Bool {
        wheelPath.continues(at: p, clock.now, within: scrollRouter.gestureTimeout) && !wheelPath.screens.isEmpty
    }

    func latchWheel(over under: Screen?, at p: CGPoint) {
        let path = wheelPath.screens.filter(isNested)
        let outside = wheelPath.taker.map { isNested($0) && $0.wheelPath.capturesScroll && !CGRect(origin: .zero, size: $0.size).contains($0.local(p)) } == true
        let isHeld = outside || under.map { sequence(first: $0) { $0.holdingScreen?() }.contains { screen in path.contains { $0 === screen } } } == true
        wheelPath.screens = isHeld ? path : []
        if !isHeld { wheelPath.taker = nil }
    }

    func passWheel(_ wheel: HostWheel, at p: CGPoint, below: ([Screen]) -> Screen?) -> Bool {
        var path = wheelPath.screens, asked = 0, waits = path.contains { $0 === wheelPath.taker }
        func next() -> Screen? {
            guard let last = path.last, !last.passesThroughNonInteractive else { return below(path) }
            return sequence(first: last) { $0.holdingScreen?() }.first { screen in !path.contains { $0 === screen } }
        }
        while let child = asked < path.count ? path[asked] : next() {
            if asked == path.count {
                path.append(child)
                wheelPath.screens = path
            }
            asked += 1
            if child === wheelPath.taker { waits = false }
            let local = child.local(p)
            child.scrollModifiers = scrollModifiers
            if child.hostTakesWheel?(local, wheel) == true || waits && child.refusesWheel?(local, wheel) == true { return true }
            let scrolls = !waits && child.scroll(local, dx: wheel.dx, dy: wheel.dy, precise: wheel.precise, modifiers: scrollModifiers)
            if scrolls || child.passesToHost(local, wheel) {
                wheelPath.taker = child
                glideOwner = GlideOwner(kind: .screen, screen: child)
                return true
            }
            guard waits || child.passesThroughNonInteractive || child.declines(wheel, at: local) else { return false }
        }
        return false
    }

    private func declines(_ wheel: HostWheel, at p: CGPoint) -> Bool {
        pageSwipes.isEmpty && !holdsPagingAxis && declinesWheel?(p, wheel) == true
    }

    public func endGlide() {
        guard let owner = glideOwner else { return }
        glideOwner = nil
        if owner.kind == .screen { owner.screen?.endGlide() }
        if owner.kind == .page, runtime.scrollHandlers, let last = owner.last { _ = turnRustPage(last, dx: 0, dy: 0, precise: true, momentum: 8) }
        if owner.kind == .host, let last = owner.last { _ = hostWheel?(last, HostWheel(momentum: .ended)) }
    }

    #if os(Linux)
    static var endsScrollAtRest = false
    #else
    static var endsScrollAtRest = true
    #endif

    static let wheelLineHeight = 40.0
    static let wheelNotchLines = 3.0

    func endScrollGesture(_ phase: LoomEventPhase) {
        wheelPath = WheelPath()
        endWindowScroll(phase == .cancelled ? .cancelled : .ended)
        endScrollRoute(phase)
    }

    func endScrollRoute(_ phase: LoomEventPhase) {
        for child in nested.values { child.endScrollRoute(phase) }
        if cancelScrollEnd != nil { endRustWheel(Int(phase.rawValue)) }
    }

    private func moveGlide(_ p: CGPoint, dx: Double, dy: Double) -> Bool {
        guard let owner = glideOwner, painter.menu == nil else { return false }
        tooltips.dismiss()
        if owner.kind == .screen {
            guard let child = owner.screen, nested.values.contains(where: { $0 === child }) else { return false }
            return child.glide(child.local(p), dx: dx, dy: dy)
        }
        if owner.kind == .host { return hostWheel?(p, HostWheel(dx: dx, dy: dy, momentum: owner.last == nil ? .began : .changed)) == true }
        return turnRustPage(p, dx: dx, dy: dy, precise: true, momentum: 4) == true
    }

    func swipe(_ pager: Element, to x: CGFloat) {
        let width = pager.pageWidth
        guard width > 0 else { return }
        let id = ObjectIdentifier(pager), offset = max(-width, min(width, pager.pagerOffset(showing: x)))
        var swipe = pageSwipes.removeValue(forKey: id) ?? PageSwipe(pager, width: width)
        swipe.cancel()
        swipe.state.record(delta: Double(offset - pager.pagerOffset), at: clock.now)
        swipe.cancel = clock.schedule(scrollRouter.gestureTimeout) { [weak self] in self?.settlePage(id) }
        pageSwipes[id] = swipe
        pager.pagerKeep = LoomPagingState.neighbor(of: pager.selectedPage, offset: Double(offset)) ?? -1
        pager.placePager(offset: offset, width: width)
        runtime.reportPage(of: pager, position: pager.pagerPosition(width: width), animated: false)
    }

    private func settlePage(_ id: ObjectIdentifier, cancelled: Bool = false) {
        guard var swipe = pageSwipes.removeValue(forKey: id) else { return }
        swipe.cancel()
        guard let pager = swipe.pager, pager.parent != nil || pager === runtime.root else { return }
        let selected = pager.selectedPage
        let target = swipe.state.finish(selected: selected, count: pager.pageCount, disabled: pager.style.disabled, offset: pager.pagerOffset, width: swipe.width, at: clock.now)
        #if LOOM_PORTABLE && !os(Android)
        if hostedPage?.settle() == true, target == selected { hostedPage?.isAwake = true }
        #endif
        (pager.revealAnimationFrom, pager.pagerOffset, pager.scrollOffset.x) = (pager.scrollOffset.x, 0, pager.pagerRest(page: selected, width: swipe.width))
        if cancelled { pager.pagerKeep = -1 }
        else if target != selected {
            runtime.write(.int(target), to: pager, directInput: true)
            relayout()
        }
        runtime.reportPage(of: pager, position: CGFloat(pager.selectedPage), animated: true)
        loom_host_redraw()
    }
}

extension Screen {
    public static var rollsWheel = false

    @discardableResult
    public func rollWheel() -> Bool {
        nested.values.reduce(rollRustWheel()) { $1.rollWheel() || $0 }
    }

    public func stopWheel() {
        rollRustWheel(stopping: true)
        for child in nested.values { child.stopWheel() }
    }
}
