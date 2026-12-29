import CLoomBridge
import LoomBridge
import Foundation
import LoomCore

extension Document {
    func paths(to selected: [Bool]) -> [Bool] {
        zip(selected, holders(of: selected) { _ in true }).map { $0 || $1 }
    }

    func holders(of selected: [Bool], through passes: (NodeKind) -> Bool = \.isTransparent) -> [Bool] {
        var holders = [Bool](repeating: false, count: nodes.count), grows = true
        while grows {
            grows = false
            for index in holders.indices.reversed() where !holders[index] && nodes[index].children.contains(where: { selected[Int($0)] || passes(nodes[Int($0)].kind) && holders[Int($0)] }) {
                (holders[index], grows) = (true, true)
            }
        }
        return holders
    }

    var cutHolders: [Bool] {
        holders(of: nodes.map { node in
            switch node.prop(.blend) {
            case nil: false
            case let .constant(name)?: Blend.cuts(name.text)
            default: true
            }
        })
    }
}

final class Transitions {
    private struct Held {
        var scroll: Element?
        var start = CGPoint.zero
        var passed = CGPoint.zero
        var origin = CGPoint.zero
        var place = CGPoint.zero
    }

    private struct Moving {
        let link: ElementLink
        let track: LoomBridgeObject
        var held = Held()
    }

    private struct Leaving {
        let element: Element
        let host: Element
        let hostLink: ElementLink
        let keptRoot: Element
        var followers: ArraySlice<Element>
        var lifted: [Element] = []
        var isMoved = false
    }

    private let isUsed: Bool
    private let swaps: [Bool]
    private var root: ElementLink?
    private var moving: [ObjectIdentifier: Moving] = [:]
    private var leaving: [Leaving] = []
    private var before: [ObjectIdentifier: [Element]] = [:]
    private var last: [ObjectIdentifier: [Element]] = [:]
    private var hosts: Set<ObjectIdentifier> = []
    private var lifted: Set<ObjectIdentifier> = []
    private var arrived: [Element] = []
    private var former: [ObjectIdentifier: (parent: Element, children: [Element])] = [:]
    private var realized: LoomWeakSet<Element>?
    private var seen: [ObjectIdentifier: Held] = [:]
    private var carried: [ObjectIdentifier: CGPoint] = [:]
    private var animation = 0.0
    var quiet = false
    private var time = 0.0
    private var blurLimit: CGFloat = 0
    private let scrollPaths: ScrollPaths?
    private var screen: (size: CGSize, scale: CGFloat)?

    init(_ document: Document, _ scrollPaths: ScrollPaths?) {
        self.scrollPaths = scrollPaths
        isUsed = document.uses(.transition)
        swaps = document.containerTransitionNodes
    }

    var isEmpty: Bool { moving.isEmpty }

    func flushed(_ result: UpdateResult, animation: Double) {
        if !result.realizedRows.isEmpty {
            if realized == nil { realized = LoomWeakSet() }
            for row in result.realizedRows { realized?.insert(row) }
        }
        guard root != nil else { return }
        self.animation = max(self.animation, animation)
        guard isUsed || self.animation > 0 else { return }
        arrived += result.changed.filter { $0.dirty.contains(.created) }
        for left in result.formerChildren {
            let children = left.parent.isLazy && realized != nil ? left.children.filter { realized?.contains($0) != true } : left.children
            if former[ObjectIdentifier(left.parent)] == nil { former[ObjectIdentifier(left.parent)] = (left.parent, children) }
            guard let host = left.parent.kind.isTransparent ? left.parent.layoutParent : left.parent else { continue }
            let scroll = Self.scroll(around: host), way = way(of: scroll), held = Held(scroll: scroll, start: way, passed: way, origin: Self.origin(of: host, in: scroll))
            for e in children where e.parent == nil && (!left.parent.isLazy || left.parent.showsRow(e)) { seen[ObjectIdentifier(e)] = held }
        }
    }

    func carry(_ scroll: Element, by distance: CGPoint) {
        let way = way(of: scroll)
        carried[ObjectIdentifier(scroll)] = CGPoint(x: way.x + distance.x, y: way.y + distance.y)
    }

    func carried(before e: Element) -> CGPoint { moving[ObjectIdentifier(e)]?.held.start ?? .zero }

    private func way(of scroll: Element?) -> CGPoint { scroll.flatMap { carried[ObjectIdentifier($0)] } ?? .zero }

    private static func scroll(around host: Element) -> Element? {
        let outer = sequence(first: host, next: \.parent).first { $0.isLazy || $0.kind.isScroll || $0.needsLayer && $0.kind != .list }
        return outer?.kind.isScroll == true ? outer : nil
    }

    private static func origin(of host: Element, in scroll: Element?) -> CGPoint {
        sequence(first: host, next: \.layoutParent).prefix { $0 !== scroll }.reduce(.zero) { CGPoint(x: $0.x + $1.layerFrame.minX, y: $0.y + $1.layerFrame.minY) }
    }

    func begin(_ root: Element, size: CGSize, scale: CGFloat, at time: Double, rests: Bool, blurLimit: CGFloat, order: (Element) -> [Element]) {
        let still = rests || self.root !== root.link || screen.map { $0.size != size || $0.scale != scale } ?? true
        (self.root, self.time, self.blurLimit) = (root.link, time, blurLimit)
        screen = (size, scale)
        if !still, !arrived.isEmpty || !former.isEmpty { change(root, order) }
        for row in realized?.live ?? [] { row.dirty = [] }
        (arrived, former, realized, seen, animation, quiet) = ([], [:], nil, [:], 0, false)
        if !moving.isEmpty { moving = moving.filter { $0.value.track.use { loom_transition_active($0, time) } } }
        leaving.removeAll { moving[ObjectIdentifier($0.element)] == nil || $0.hostLink !== $0.host.link }
        for ghost in leaving {
            guard var held = moving[ObjectIdentifier(ghost.element)]?.held, let scroll = held.scroll else { continue }
            let way = way(of: scroll), origin = Self.origin(of: ghost.host, in: scroll)
            if way != held.passed {
                held.place.x += way.x - held.passed.x - origin.x + held.origin.x
                held.place.y += way.y - held.passed.y - origin.y + held.origin.y
            }
            (held.passed, held.origin) = (.zero, origin)
            moving[ObjectIdentifier(ghost.element)]?.held = held
        }
        carried = [:]
        if !leaving.isEmpty || !hosts.isEmpty { arrange(order) }
    }

    func pose(_ e: Element) -> LoomTransitionPose? {
        guard !moving.isEmpty, let motion = moving[ObjectIdentifier(e)], motion.link === e.link else { return nil }
        var pose = motion.track.use { loom_transition_pose($0, time) }
        pose.x += motion.held.place.x
        pose.y += motion.held.place.y
        return pose
    }

    func drop(_ e: Element) { moving[ObjectIdentifier(e)] = nil }

    func lifts(_ e: Element) -> Bool { !lifted.isEmpty && lifted.contains(ObjectIdentifier(e)) }

    func leaving(before e: Element) -> [Element] { before.isEmpty ? [] : before[ObjectIdentifier(e)] ?? [] }

    func leaving(lastIn host: Element) -> [Element] { last.isEmpty ? [] : last[ObjectIdentifier(host)] ?? [] }

    private func arrange(_ order: (Element) -> [Element]) {
        var shown: [ObjectIdentifier: Set<ObjectIdentifier>] = [:], next: [ObjectIdentifier: ObjectIdentifier] = [:]
        let ghosts = leaving.filter { !$0.isMoved }.sorted { $0.followers.startIndex < $1.followers.startIndex }
        func follower(of ghost: Leaving) -> ObjectIdentifier? {
            let host = ObjectIdentifier(ghost.host), present = shown[host] ?? Set(Self.drawn(in: ghost.host, order).map(ObjectIdentifier.init))
            shown[host] = present
            return ghost.followers.lazy.map(ObjectIdentifier.init).first { present.contains($0) || next[$0] != nil }
        }
        for ghost in ghosts.reversed() { next[ObjectIdentifier(ghost.element)] = follower(of: ghost).map { next[$0] ?? $0 } ?? ObjectIdentifier(ghost.host) }
        var below: [ObjectIdentifier: [Element]] = [:], above: [ObjectIdentifier: [Element]] = [:]
        for ghost in leaving where ghost.isMoved {
            if let view = follower(of: ghost) { below[view, default: []].append(ghost.element) } else { above[ObjectIdentifier(ghost.host), default: []].append(ghost.element) }
        }
        (before, last, hosts) = ([:], [:], Set(shown.keys))
        lifted = Set(leaving.lazy.flatMap(\.lifted).map(ObjectIdentifier.init))
        for ghost in ghosts {
            let id = ObjectIdentifier(ghost.element), host = ObjectIdentifier(ghost.host), view = next[id] ?? host, elements = (below[id] ?? []) + [ghost.element]
            if view == host { last[host, default: []] += elements } else { before[view, default: []] += elements }
        }
        for (view, elements) in below where next[view] == nil { before[view] = Element.stackedByDepth((before[view] ?? []) + elements) }
        for (host, elements) in above { last[host] = Element.stackedByDepth((last[host] ?? []) + elements) }
    }

    private static func drawn(in host: Element, _ order: (Element) -> [Element]) -> [Element] {
        order(host).flatMap { $0.kind.isTransparent ? drawn(in: $0, order) : [$0] }
    }

    private func change(_ root: Element, _ order: (Element) -> [Element]) {
        var known = [ObjectIdentifier(root): !root.style.hidden]
        if quiet { animation = 0 }
        var left: Set<ObjectIdentifier> = []
        for (parent, _) in former.values {
            let host = (parent.kind.isTransparent ? parent.layoutParent : parent) ?? root
            if !swaps.contains(host.node), !isInBuiltRow(host), left.insert(ObjectIdentifier(host)).inserted, Self.isShown(host, &known) { leave(host, order) }
        }
        guard !quiet else { return }
        for e in arrived where (animation > 0 || !e.style.transition.isEmpty) && e.needsLayer && !e.isRealizedRow && Self.isShown(e, &known) { enter(e) }
    }

    private func isInBuiltRow(_ e: Element) -> Bool {
        realized != nil && sequence(first: e, next: \.parent).contains { $0.dirty.contains(.created) && $0.parent?.isLazy == true }
    }

    private static func isShown(_ e: Element, _ known: inout [ObjectIdentifier: Bool]) -> Bool {
        if let shown = known[ObjectIdentifier(e)] { return shown }
        let shown = !e.style.hidden && e.parent.map { $0.hostsChosenAlternative(e) && (!$0.isLazy || $0.showsRow(e)) && isShown($0, &known) } == true
        known[ObjectIdentifier(e)] = shown
        return shown
    }

    private func enter(_ e: Element) {
        guard LoomTransition.entering(e, holdsLayer: \.needsLayer) != nil else { return }
        moving[ObjectIdentifier(e)] = start(e)
    }

    private func start(_ e: Element, exit: LoomExit? = nil) -> Moving? {
        let owner: Element, operation: UInt8, timing: LoomTransitionTiming
        switch exit {
        case nil:
            (owner, operation, timing) = (e, 0, .init(e.style.animationCurve))
        case let .transition(_, source):
            (owner, operation, timing) = (source, 1, .init(source.style.animationCurve))
        case let .own(curve):
            (owner, operation, timing) = (e, 2, .init(curve))
        case let .timed(duration):
            (owner, operation, timing) = (e, 2, .init(LoomCurve(kind: .timing("linear"), duration: duration, delay: 0)))
        }
        let previous = moving[ObjectIdentifier(e)].flatMap { $0.link === e.link ? $0.track : nil }
        let text = owner.style.transition, f = e.frame
        let answer = withExtendedLifetime(previous) {
            loom_transition_start(previous?.id ?? 0, operation, text, text.utf8.count,
                                  LoomControlRect(x: f.origin.x, y: f.origin.y, width: f.size.width, height: f.size.height),
                                  Double(e.layoutParent?.frame.width ?? .nan), e.mirroredInParent, timing,
                                  owner.style.animation, animation, blurLimit, time)
        }
        guard answer.id != 0, let track = try? LoomBridgeObject(answer) else { return nil }
        return Moving(link: e.link, track: track)
    }

    private func siblings(in parent: Element) -> [Element] {
        var views: [Element] = []
        func gather(_ parent: Element) {
            for e in former[ObjectIdentifier(parent)]?.children ?? parent.children where !e.style.hidden && (e.parent != nil || !parent.isLazy || seen[ObjectIdentifier(e)] != nil) {
                if e.kind.isTransparent, e.style.zIndex == 0 { gather(e) } else { views.append(e) }
            }
        }
        gather(parent)
        return views
    }

    private static func removedRoot(of e: Element, in host: Element) -> Element? {
        var root = e
        while let parent = root.parent {
            guard parent !== host else { return nil }
            root = parent
        }
        return root
    }

    private func leave(_ host: Element, _ order: (Element) -> [Element]) {
        let views = Self.drawn(in: host) { Element.stackedByDepth(siblings(in: $0)) }
        var moved: [(index: Int, sinks: String?)] = []
        func depart(_ e: Element, of root: Element, by exit: LoomExit, before followers: ArraySlice<Element>?, without lifted: [Element] = []) {
            let id = ObjectIdentifier(e)
            guard var motion = start(e, exit: exit) else { return }
            motion.held = seen[ObjectIdentifier(root)] ?? Held()
            if followers == nil { motion.held.place = liftOffset(of: e) }
            moving[id] = motion
            var sinks: String?
            if case let .transition(side, owner) = exit, side.sinksBelowSiblings { sinks = LoomSinkOrder.prefix(of: owner.style.id) }
            if sinks != nil || followers == nil { moved.append((leaving.count, sinks)) }
            leaving.append(Leaving(element: e, host: host, hostLink: host.link, keptRoot: root, followers: followers ?? [], lifted: lifted))
        }
        for (index, e) in views.enumerated() where e.renderObject != nil && (e.renderObject as? Look)?.skipped != true && (host.kind != .fits || e.frame.size != .zero) {
            guard let root = Self.removedRoot(of: e, in: host), let exit = LoomExit(e, root: root, ownFade: root.style.ownFade, animation: animation) else { continue }
            var lifted: [Element] = [], known = [ObjectIdentifier(e): true]
            if case let .transition(side, _) = exit {
                for (view, own) in LoomExitLifting.views(in: e, leavingBy: side, isShown: { $0.needsLayer && $0.renderObject != nil && Self.isShown($0, &known) }) {
                    depart(view, of: root, by: .transition(own, view), before: nil)
                    lifted.append(view)
                }
            }
            depart(e, of: root, by: exit, before: views[(index + 1)...], without: lifted)
        }
        if !moved.isEmpty { restack(moved, in: host, order) }
    }

    private func restack(_ moved: [(index: Int, sinks: String?)], in host: Element, _ order: (Element) -> [Element]) {
        let drawn = Self.drawn(in: host, order), shown = Set(drawn.map(ObjectIdentifier.init))
        let stays = Self.drawn(in: host, \.children).filter { shown.contains(ObjectIdentifier($0)) }
        var places = Dictionary(zip(stays.map(ObjectIdentifier.init), stays.indices)) { first, _ in first }, next = stays.count
        for e in Self.drawn(in: host, siblings(in:)).reversed() {
            next = places[ObjectIdentifier(e)] ?? next
            places[ObjectIdentifier(e)] = next
        }
        let depths = drawn.map { ($0.style.zIndex, places[ObjectIdentifier($0)] ?? 0) }
        for (index, sinks) in moved {
            let e = leaving[index].element, own = places[ObjectIdentifier(e)]
            let target = sinks.flatMap { LoomSinkOrder.target(from: own ?? stays.count, prefix: $0) { stays[$0].style.id } }
            guard let place = target ?? (own == nil ? stays.count : nil) else { continue }
            let first = depths.firstIndex { $0 >= (e.style.zIndex, place) } ?? drawn.count
            (leaving[index].followers, leaving[index].isMoved) = (drawn[first...], true)
        }
    }

    private func liftOffset(of e: Element) -> CGPoint {
        let center = CGPoint(x: e.frame.width / 2, y: e.frame.height / 2), shown = Painter.window(e, nil, scrollPaths).apply(center), own = Painter.pose(e, nil, scrollPaths).apply(center)
        return CGPoint(x: shown.x - own.x, y: shown.y - own.y)
    }
}

extension LoomTransitionPose {
    var offset: CGPoint { CGPoint(x: x, y: y) }
    var blur: Self { self }
    func over(_ blur: Double) -> Double { Look.blur(blur * own + radius) }
}

private extension LoomTransitionTiming {
    init(_ curve: LoomCurve?) {
        self.init()
        guard let curve else { return }
        (duration, delay) = (curve.duration, curve.delay)
        switch curve.kind {
        case let .timing(name): kind = loom_curve_name(name, name.utf8.count, true).kind
        case let .bezier(x, y, u, v): (kind, a, b, c, d) = (6, x, y, u, v)
        case let .spring(mass, stiffness, damping, span): (kind, a, b, c, d) = (7, mass, stiffness, damping, span)
        }
    }
}

private extension [Bool] {
    func contains(_ node: Int32) -> Bool { indices.contains(Int(node)) && self[Int(node)] }
}
