import CLoomHost
import LoomCore
import LoomGeometry

final class ScrollActions {
    private struct Motion {
        weak var scroll: Element?
        weak var target: Element?
        let request: LoomScrollRequest
        let from: CGFloat
        let to: CGFloat
        let start: Double
    }

    private var motions: [ObjectIdentifier: Motion] = [:]
    private var requests: [LoomScrollRequest] = []

    func install(in libraries: LoomLibraries, for document: Document) -> LoomLibraries {
        let actions: [String: ([Value]) -> LoomScrollRequest?] = [
            "scroll.to": LoomScrollRequest.parseScrollTo,
            "scroll.by": LoomScrollRequest.parseScrollBy,
            "scroll.toOffset": LoomScrollRequest.parseScrollToOffset,
            "scroll.reveal": LoomScrollRequest.parseScrollReveal
        ]
        guard document.functions.contains(where: { actions[$0] != nil }) else { return libraries }
        let result = LoomLibraries().merged(with: libraries)
        for (name, parse) in actions where document.functions.contains(name) {
            result.implementAction(name) { [weak self] args, _ in
                guard let self, let request = parse(args) else { return }
                self.requests.append(request)
                loom_host_redraw()
            }
        }
        return result
    }

    var keptTargets: [Element] { motions.values.compactMap { $0.target } }

    func cancel(_ scroll: Element) { motions[ObjectIdentifier(scroll)] = nil }

    func update(_ screen: Screen, session: LoomLayoutSession, size: CGSize, time: Double) -> Bool {
        guard !requests.isEmpty || !motions.isEmpty else { return false }
        let pending = requests
        requests.removeAll()
        let kept = session.keptElements
        defer { session.keptElements = kept }
        for request in pending {
            guard let target = find(request.id, session, size),
                  !sequence(first: target, next: { $0.parent }).contains(where: { $0.style.hidden }),
                  let (scroll, offset) = destination(request, target), offset.isFinite else { continue }
            screen.endGlide()
            cancel(scroll)
            let current = position(scroll), end = clamp(scroll, offset)
            if request.animated && !screen.reducesMotion && !scroll.isPager && current != end {
                motions[ObjectIdentifier(scroll)] = Motion(scroll: scroll, target: target, request: request, from: current, to: end, start: time)
            } else {
                move(screen, scroll, end)
                settle(request, target, scroll, screen, session, size)
            }
        }
        var needsLayout = false
        for (id, motion) in motions {
            guard let scroll = motion.scroll, let target = motion.target,
                  target.style.id == motion.request.id, screen.fieldIsVisible(target) else {
                motions[id] = nil
                continue
            }
            let t = screen.reducesMotion ? 1 : min(1, max(0, (time - motion.start) / 0.3))
            let remaining = CGFloat((1 - t) * (1 - t) * (1 - t))
            let end = revisedOffset(motion.request, target, scroll) ?? motion.to
            move(screen, scroll, clamp(scroll, end + (motion.from - end) * remaining))
            if t == 1 {
                motions[id] = nil
                settle(motion.request, target, scroll, screen, session, size)
            } else {
                needsLayout = true
            }
        }
        if needsLayout { _ = session.layout(in: size) }
        return !motions.isEmpty
    }

    private func revisedOffset(_ request: LoomScrollRequest, _ target: Element, _ scroll: Element) -> CGFloat? {
        switch request.target {
        case .offset, .by: return nil
        case .anchor, .reveal:
            guard let (owner, offset) = destination(request, target), owner === scroll, offset.isFinite else { return nil }
            return clamp(scroll, offset)
        }
    }

    private func settle(_ request: LoomScrollRequest, _ target: Element, _ scroll: Element,
                        _ screen: Screen, _ session: LoomLayoutSession, _ size: CGSize) {
        session.keptElements.append(target)
        _ = session.layout(in: size)
        for _ in 0..<3 {
            guard let end = revisedOffset(request, target, scroll), abs(end - position(scroll)) > 0.5 else { break }
            move(screen, scroll, end)
            _ = session.layout(in: size)
        }
    }

    private func find(_ id: String, _ session: LoomLayoutSession, _ size: CGSize) -> Element? {
        guard let root = session.runtime.root else { return nil }
        func match(_ node: Element) -> Element? {
            if node.style.id == id { return node }
            for child in node.children {
                if let target = match(child) { return target }
            }
            return nil
        }
        if let element = match(root) { return element }
        guard let row = session.runtime.realizeRow(withId: id) else { return nil }
        session.keptElements.append(row)
        _ = session.layout(in: size)
        return match(row)
    }

    private func position(_ e: Element) -> CGFloat {
        e.kind == .hscroll ? e.scrollOffset.x : e.scrollOffset.y
    }

    private func clamp(_ e: Element, _ value: CGFloat) -> CGFloat {
        e.kind == .hscroll ? LoomScrollTargeting.clampedOffset(value, contentLength: e.contentSize.width, viewportLength: e.frame.width) : min(e.maxScrollOffset, max(0, value))
    }

    private func move(_ screen: Screen, _ scroll: Element, _ value: CGFloat) {
        let step = ScrollStep(targetID: scroll.style.id, axis: scroll.kind == .hscroll ? .horizontal : .vertical,
                              newOffset: Double(value), consumed: Double(value - position(scroll)))
        screen.apply(step, to: scroll, fromAction: true)
    }

    private func destination(_ request: LoomScrollRequest, _ target: Element) -> (Element, CGFloat)? {
        switch request.target {
        case let .offset(value):
            return target.kind.isScroll ? (target, target.leadingScrollOffset(value)) : nil
        case let .by(delta):
            guard target.kind.isScroll else { return nil }
            let current = target.kind == .hscroll ? target.leadingScrollOffset(position(target)) : position(target)
            return (target, target.leadingScrollOffset(current + delta))
        case let .anchor(anchor, _) where target.kind.isScroll:
            let end = LoomScrollTargeting.isEndAnchor(anchor)
            let edge = end ? clamp(target, .greatestFiniteMagnitude) : 0
            return (target, target.kind == .hscroll ? target.leadingScrollOffset(edge) : edge)
        default: break
        }
        var frame = target.frame
        var parent = target.layoutParent
        while let scroll = parent {
            frame = frame.offsetBy(dx: -scroll.scrollOffset.x, dy: -scroll.scrollOffset.y)
            let viewport = CGRect(origin: .zero, size: scroll.frame.size)
            if case let .reveal(gap) = request.target, scroll.kind == .scroll {
                return LoomScrollTargeting.revealRowOffset(rowFrame: frame, viewportFrame: viewport, scrollOffsetY: scroll.scrollOffset.y,
                    insetTop: scroll.contentInsetTop, insetBottom: scroll.contentInsetBottom, gap: gap).map { (scroll, $0) }
            }
            if case let .anchor(anchor, offset) = request.target, scroll.kind.isScroll {
                return LoomScrollTargeting.elementTargetOffset(elementFrame: frame, viewportFrame: viewport,
                    scrollOffset: scroll.scrollOffset, viewportSize: scroll.frame.size, insetTop: scroll.contentInsetTop,
                    insetBottom: scroll.contentInsetBottom, horizontal: scroll.kind == .hscroll, rightToLeft: scroll.rightToLeft,
                    isPager: scroll.isPager, anchor: anchor, offset: offset).map { (scroll, $0) }
            }
            frame = frame.offsetBy(dx: scroll.frame.minX, dy: scroll.frame.minY)
            parent = scroll.layoutParent
        }
        return nil
    }
}
