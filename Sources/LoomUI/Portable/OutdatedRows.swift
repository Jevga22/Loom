import Foundation
import LoomCore

struct OutdatedRows {
    static let minimum = 8

    let viewport: CGFloat
    let top: CGFloat
    let margin: CGFloat
    let needsShaping: (Element) -> Bool
    let isHeld: (Element) -> Bool

    static func mayRelease(_ list: Element) -> Bool {
        guard list.touched, !list.isLazyGrid, list.children.count > minimum else { return false }
        var changed = 0
        for row in list.children where row.touched {
            changed += 1
            if changed == minimum { return true }
        }
        return false
    }

    func indices(in list: Element) -> [Int] {
        guard viewport > 0 else { return [] }
        let rows = list.children.compactMap { row in
            row.locals.last?.asInt.map { (index: $0, element: row, before: Self.placed(row), now: Self.offset(of: $0, in: list)) }
        }
        let anchor = rows.filter { $0.before.map { $0.upperBound > top && $0.lowerBound < top + viewport } ?? false }
            .min { ($0.before?.lowerBound ?? 0) < ($1.before?.lowerBound ?? 0) }
        let shift = anchor.map { $0.now - ($0.before?.lowerBound ?? $0.now) } ?? 0
        let far = rows.filter { row in
            !isNear(row.now...row.now) && !isNear(row.now - shift...row.now - shift) && !(row.before.map(isNear) ?? false)
        }
        guard far.count >= Self.minimum else { return [] }
        let outdated = far.filter { Self.isPlain($0.element) && !isHeld($0.element) && hasOutdatedText($0.element) }
        return outdated.count >= Self.minimum ? outdated.map(\.index) : []
    }

    private func isNear(_ span: ClosedRange<CGFloat>) -> Bool {
        span.upperBound > top - viewport * margin && span.lowerBound < top + viewport * (1 + margin)
    }

    private func hasOutdatedText(_ element: Element) -> Bool {
        guard element.touched, !element.style.hidden else { return false }
        return element.kind == .text ? needsShaping(element) : element.children.contains(where: hasOutdatedText)
    }

    private static func placed(_ row: Element) -> ClosedRange<CGFloat>? {
        guard let frame = row.layoutChildren.first?.frame, frame.height > 0 else { return nil }
        return frame.minY...frame.maxY
    }

    private static func offset(of index: Int, in list: Element) -> CGFloat {
        let offsets = list.rowOffsets
        return list.offsetsLaidOut && offsets.count == list.rowCount && index < offsets.count ? offsets[index] : CGFloat(index) * list.rowHeightEstimate
    }

    static func isPlain(_ element: Element) -> Bool {
        guard element.style.onAppear == nil, element.style.onDisappear == nil else { return false }
        switch element.kind {
        case .vstack, .hstack, .zstack, .grid, .wrap, .group, .conditional, .forEach, .fits, .text, .image, .svg, .spacer, .divider, .rect, .circle, .button:
            return element.children.allSatisfy(isPlain)
        default:
            return false
        }
    }
}
