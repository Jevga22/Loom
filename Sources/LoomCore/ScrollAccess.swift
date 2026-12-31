import CLoomBridge
import LoomGeometry

public enum LoomScrollPage: UInt8, Sendable {
    case left, right, up, down
}

extension Element {
    private func viewport(_ value: CGFloat) -> LoomScrollViewport {
        .init(value: value, content: kind == .hscroll ? contentSize.width : contentSize.height, length: kind == .hscroll ? frame.width : frame.height,
              leading: contentInsetTop, trailing: contentInsetBottom, horizontal: kind == .hscroll)
    }
    public var scrollPosition: CGFloat {
        get { kind == .hscroll ? scrollOffset.x : scrollOffset.y }
        set { if kind == .hscroll { scrollOffset.x = newValue } else { scrollOffset.y = newValue } }
    }

    public var overscroll: CGFloat { scrollPosition - min(max(0, scrollPosition), furthestScrollOffset) }

    package var scrollArea: LoomScrollArea { loom_scroll_area(viewport(scrollPosition), kind.isScroll, isPager) }
    public var furthestScrollOffset: CGFloat { kind == .hscroll ? CGFloat(scrollArea.limit) : maxScrollOffset }
    public var scrolledFraction: Double { scrollArea.fraction }

    public func scrollOffset(turning page: LoomScrollPage) -> CGFloat? {
        let target = loom_scroll_turn(viewport(scrollPosition), page.rawValue)
        return target.isNaN ? nil : CGFloat(target)
    }

    public func clampedScrollOffset(_ offset: CGFloat) -> CGFloat { min(max(0, offset), furthestScrollOffset) }

    public var isAtBottom: Bool { scrollOffset.y >= maxScrollOffset - 0.5 }

    public func settleScroll(at offset: CGFloat) {
        scrollPosition = offset
        let bottom = loom_scroll_settle(viewport(offset))
        if bottom >= 0 { sticksToBottom = bottom != 0 }
    }

    public func moveScroll(by distance: CGFloat) -> Bool {
        let move = loom_scroll_move(viewport(scrollPosition), distance)
        guard !move.offset.isNaN else { return false }
        scrollPosition = move.offset
        if move.bottom >= 0 { sticksToBottom = move.bottom != 0 }
        return true
    }
}
