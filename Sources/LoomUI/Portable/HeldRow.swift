import CLoomBridge
import Foundation
import LoomCore

extension LoomHeldRow {
    init?(firstShownIn scroll: Element, of runtime: LoomRustSession) {
        for rows in runtime.lazyForEaches {
            guard let (owner, top) = rows.verticalListPlace, owner === scroll,
                  let (key, offset) = LoomRowSearch.firstShown(in: rows, from: scroll.scrollOffset.y - top, height: scroll.frame.height, key: { runtime.rowKey(of: $0) }) else { continue }
            self.init(key: key, offset: top + offset - scroll.scrollOffset.y)
            return
        }
        return nil
    }
}

public extension LoomPageView {
    func rowPosition(in scope: String) -> LoomView.LoomScrollPosition? {
        if let view = self as? LoomView { return view.scrollPosition(id: scope) }
        guard let page = rowSession?.handle, var reply = page.observe([.string("heldRow"), .string(scope), .double(0)]),
              let offset = reply.double(), let key = reply.value() else { return nil }
        return .init(key: key, offset: offset)
    }

    func rowViewport(in scope: String) -> (offset: CGFloat, height: CGFloat, limit: CGFloat)? {
        if let view = self as? LoomView {
            guard let scroll = view.scrollElement(id: scope) else { return nil }
            return (scroll.scrollOffset.y, scroll.frame.height, scroll.maxScrollOffset)
        }
        return LoomPageScroll(rowSession?.handle, named: scope).map { ($0.scrollOffset.y, $0.frame.height, max(0, $0.contentSize.height - $0.frame.height)) }
    }

    var pageScroll: (any LoomScrollMetrics)? {
        if let view = self as? LoomView { return view.firstScroll() }
        return LoomPageScroll(rowSession?.handle)
    }

    func scrollPage(to y: CGFloat, animated: Bool) {
        if let view = self as? LoomView {
            if let scroll = view.firstScroll() { view.scroll(scroll, toOffset: y, animated: animated) }
            return
        }
        guard let session = rowSession, let scroll = LoomPageScroll(session.handle),
              session.request([.string("scrollFlight"), .int(Int(truncatingIfNeeded: scroll.identity)), .double(y - scroll.scrollOffset.y), .bool(animated)], observing: true) != nil else { return }
        session.dirty = true
        needsLayout = true
    }

    func scrollRows(in scope: String, to y: CGFloat, animated: Bool) {
        if let view = self as? LoomView {
            if let scroll = view.scrollElement(id: scope) { view.scroll(scroll, toOffset: y, animated: animated) }
            return
        }
        guard let session = rowSession, let page = session.handle else { return }
        let name = Array(scope.utf8)
        if loom_scroll_enqueue(page.id, name, name.count, 2, [], 0, y, animated, .nan, true).taken {
            session.dirty = true
            needsLayout = true
            updateNow()
        }
    }

    func holdRows(in scope: String, at position: LoomView.LoomScrollPosition?) {
        if let view = self as? LoomView { _ = view.setScrollPosition(position, inScrollWithID: scope); return }
        guard rowSession?.request([.string("holdRow"), .string(scope)] + (position.map { [$0.key, .double($0.offset), .bool(false)] } ?? [])) != nil, position != nil else { return }
        needsLayout = true
        updateNow()
    }

    func updateRows(in scope: String, holding position: LoomView.LoomScrollPosition?, keepingOffset: Bool, animated: Bool) {
        if let view = self as? LoomView {
            let duration = view.structuralAnimation
            if !animated { view.structuralAnimation = 0 }
            if let position { _ = view.setScrollPosition(position, inScrollWithID: scope, updateImmediately: false) }
            if keepingOffset, let scroll = view.scrollElement(id: scope) { view.updateNow(preservingScrollOffsetOf: scroll) }
            else { view.updateNow() }
            if position != nil { _ = view.setScrollPosition(nil, inScrollWithID: scope) }
            view.structuralAnimation = duration
            return
        }
        guard let session = rowSession else { return }
        if let position {
            _ = session.request([.string("holdRow"), .string(scope), position.key, .double(position.offset), .bool(true)])
        } else if keepingOffset, let scroll = LoomPageScroll(session.handle, named: scope) {
            _ = session.handle?.observe([.string("keepOffset"), .int(Int(truncatingIfNeeded: scroll.identity))])
        }
        needsLayout = true
        updateNow()
    }
}

public extension LoomView {
    struct LoomScrollPosition: Equatable {
        public var key: Value
        public var offset: CGFloat
        public init(key: Value, offset: CGFloat) { (self.key, self.offset) = (key, offset) }
        var row: LoomHeldRow { LoomHeldRow(key: key, offset: offset) }
    }
    func scrollElement(id: String) -> Element? { scrollIndex.scroll(id: id, in: runtime, committed: committed) }
    func scrollPosition() -> LoomScrollPosition? { firstScroll().flatMap { scrollPosition(of: $0) } }
    func scrollPosition(id: String) -> LoomScrollPosition? { scrollElement(id: id).flatMap { scrollPosition(of: $0) } }
    func scrollPosition(of scroll: Element) -> LoomScrollPosition? {
        if let rowPage { return rowPage.heldPosition(scroll) }
        return LoomHeldRow(firstShownIn: scroll, of: runtime).map { LoomScrollPosition(key: $0.key, offset: $0.offset) }
    }
    func setScrollPosition(_ position: LoomScrollPosition?, in scroll: Element? = nil, updateImmediately: Bool = true) {
        if let rowPage { return rowPage.holdPosition(position, scroll ?? firstScroll(), updateImmediately, false) }
        #if DEBUG
        if LoomView.anchorLog { NSLog("loom.anchor hold %@ offset %.1f", position.map { "\($0)" } ?? "release", (scroll ?? firstScroll())?.scrollOffset.y ?? -1) }
        #endif
        if let scroll { heldRows.set(position?.row, in: scroll) } else { heldRows.first = position?.row }
        if updateImmediately, position != nil, committed { forceUpdate() }
    }
    @discardableResult
    func setScrollPosition(_ position: LoomScrollPosition?, inScrollWithID id: String, updateImmediately: Bool = true) -> Bool {
        guard let scroll = scrollElement(id: id) else { return false }
        setScrollPosition(position, in: scroll, updateImmediately: updateImmediately); return true
    }
    func anchorNextUpdate(_ position: LoomScrollPosition, in scroll: Element) {
        if let rowPage { return rowPage.holdPosition(position, scroll, false, true) }
        heldRows.set(position.row, in: scroll, once: true)
    }
}

extension LoomView {
    #if DEBUG
    static let anchorLog = ProcessInfo.processInfo.environment["TG_LOOM_ANCHOR_LOG"] == "1"
    #endif
    func releaseHeldPositionForNavigation(_ scroll: Element? = nil) {
        if let rowPage { return rowPage.holdPosition(nil, scroll, false, false) }
        heldRows.release(scroll, firstScroll: scrollIndex.first(in: runtime))
    }
    func land(_ position: LoomScrollPosition, in scroll: Element) -> CGFloat {
        if let rowPage { rowPage.holdPosition(position, scroll, true, true) }
        else { anchorNextUpdate(position, in: scroll); forceUpdate() }
        return scroll.scrollPosition
    }
    private func visitHeldRows(_ visit: (Element, LoomHeldRow, ObjectIdentifier?) -> Void) {
        if let row = heldRows.first, let scroll = scrollIndex.first(in: runtime) { visit(scroll, row, nil) }
        for (id, held) in heldRows.lists {
            if let scroll = held.scroll { visit(scroll, held.row, id) } else { heldRows.lists[id] = nil }
        }
    }
    func rebaseHeldRows() {
        visitHeldRows { scroll, row, id in
            let source = runtime
            if let offset = row.settledOffset(in: scroll, of: source), runtime === source, heldRows[id] == row { heldRows[id]?.offset = offset }
        }
    }
    func placeHeldRows() -> Bool {
        var moved = false
        visitHeldRows { scroll, row, id in
            let source = runtime
            guard let place = row.place(in: scroll, of: source), runtime === source, heldRows[id] == row else { return }
            if row.index != place.index { heldRows[id]?.index = place.index }
            guard let target = place.target else { return }
            if let entry = scrollReplies.entry(scroll) { _ = loom_scroll_install(entry.ticket, scroll.scrollOffset.y, target, scroll.maxScrollOffset, 1, runtime.pageTime) }
            setAnchoredOffset(scroll, target)
            moved = true
        }
        return moved
    }
}
