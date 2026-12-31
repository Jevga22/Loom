import LoomGeometry

public enum LoomScrollPage: UInt8, Sendable {
    case left, right, up, down
}

extension Element {
    public var scrollPosition: CGFloat {
        get { kind == .hscroll ? scrollOffset.x : scrollOffset.y }
        set { if kind == .hscroll { scrollOffset.x = newValue } else { scrollOffset.y = newValue } }
    }

    public var overscroll: CGFloat { scrollPosition - min(max(0, scrollPosition), furthestScrollOffset) }

    public var furthestScrollOffset: CGFloat { kind == .hscroll ? max(0, contentSize.width - frame.width) : maxScrollOffset }
    public var scrolledFraction: Double { furthestScrollOffset > 0 ? Double(scrollPosition) / Double(furthestScrollOffset) : 0 }

    public func scrollOffset(turning page: LoomScrollPage) -> CGFloat? {
        let horizontal = kind == .hscroll
        guard (page == .left || page == .right) == horizontal else { return nil }
        let step = horizontal ? max(1, frame.width - 24) : max(1, frame.height - contentInsetTop - contentInsetBottom - 24)
        let target = scrollPosition + (page == .left || page == .up ? -step : step)
        return target.isNaN ? nil : target
    }

    public func clampedScrollOffset(_ offset: CGFloat) -> CGFloat { min(max(0, offset), furthestScrollOffset) }

    public var isAtBottom: Bool { scrollOffset.y >= maxScrollOffset - 0.5 }

    public func settleScroll(at offset: CGFloat) {
        scrollPosition = offset
        if kind != .hscroll { sticksToBottom = offset >= maxScrollOffset - 0.5 }
    }

    public func moveScroll(by distance: CGFloat) -> Bool {
        let target = clampedScrollOffset(scrollPosition + distance)
        guard target != scrollPosition else { return false }
        settleScroll(at: target)
        return true
    }
}
