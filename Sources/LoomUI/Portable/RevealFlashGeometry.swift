import Foundation
import LoomCore

enum LoomRevealFlashGeometry {
    static func scrollAncestor(_ e: Element) -> Element? {
        var p = e.layoutParent
        while let x = p, x.kind != .scroll { p = x.layoutParent }
        return p
    }

    static func revealRowFrame(_ row: Element, absoluteFrame: (Element) -> CGRect) -> CGRect {
        var frame = absoluteFrame(row)
        guard let parent = row.layoutParent, let i = parent.layoutChildren.firstIndex(where: { $0 === row }), i + 1 < parent.layoutChildren.count else { return frame }
        let next = parent.layoutChildren[i + 1]
        if next.kind == .divider || (next.kind == .spacer && next.frame.height == 1) {
            frame = frame.union(absoluteFrame(next))
        }
        return frame
    }

    static func revealCard(_ row: Element, below scroll: Element?) -> Element? {
        var p = row.layoutParent
        while let x = p, x !== scroll {
            if x.style.clip && x.style.cornerRadius > 0 { return x }
            p = x.layoutParent
        }
        return nil
    }

    static func placement<Host>(row: Element, scroll: Element?, boundsWidth: CGFloat, content: Host,
                                absoluteFrame: (Element) -> CGRect, cardHost: (Element) -> Host?,
                                scrollHost: (Element) -> Host?) -> (Host, CGRect) {
        var frame = revealRowFrame(row, absoluteFrame: absoluteFrame)
        frame.origin.x = 0
        if let card = revealCard(row, below: scroll), let host = cardHost(card) {
            let cardFrame = absoluteFrame(card)
            frame.origin.y = frame.minY - cardFrame.minY
            frame.size.width = cardFrame.width
            return (host, frame)
        }
        if let scroll, let host = scrollHost(scroll) {
            frame.origin.y = frame.minY - absoluteFrame(scroll).minY + scroll.scrollOffset.y
            frame.size.width = scroll.frame.width
            return (host, frame)
        }
        frame.size.width = boundsWidth
        return (content, frame)
    }
}
