import Foundation

struct FindReveal {
    private let first: CGRect
    private var span: CGRect

    init?(_ rects: [CGRect]) {
        guard let first = rects.first else { return nil }
        self.first = first
        span = rects.dropFirst().reduce(first) { $0.union($1) }
    }

    mutating func offset(in scroll: LoomRevealGeometry, convert: (CGRect) -> CGRect) -> CGFloat? {
        var target = convert(span)
        if target.height > scroll.viewport - scroll.insetBottom {
            span = first
            target = convert(first)
        }
        return scroll.centeredOffset(rowY: target.minY, rowHeight: target.height)
    }

    func distance(from offset: CGFloat, viewport: CGFloat, content: CGFloat, convert: (CGRect) -> CGRect) -> CGFloat {
        let centered = convert(first).midX - viewport / 2
        return min(max(0, centered), max(0, content - viewport)) - offset
    }
}
