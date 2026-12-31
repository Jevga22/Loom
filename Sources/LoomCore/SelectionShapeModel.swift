import CLoomBridge
import Foundation
import LoomGeometry

public enum LoomSelectionShapeModel {
    public enum Step: Equatable { case move(CGPoint), line(CGPoint), curve(CGPoint, CGPoint, CGPoint), close }

    public static func steps(_ rects: [CGRect], radius: CGFloat) -> [Step] {
        guard (1...1_048_576).contains(rects.count) else { return [] }
        let lines = rects.map(LoomControlRect.init)
        var steps = Array(repeating: LoomInkPathStep(), count: min(lines.count * 10, 4096))
        let count = loom_ink_selection(lines, lines.count, radius, &steps, steps.count)
        if count > steps.count {
            steps = Array(repeating: LoomInkPathStep(), count: count)
            guard loom_ink_selection(lines, lines.count, radius, &steps, count) == count else { return [] }
        }
        return steps.prefix(count).map { step in
            let point = CGPoint(x: step.x, y: step.y)
            switch step.kind {
            case 0: return .move(point)
            case 1: return .line(point)
            case 2: return .curve(CGPoint(x: step.ax, y: step.ay), CGPoint(x: step.bx, y: step.by), point)
            default: return .close
            }
        }
    }

    public static func radius(lineHeight: CGFloat) -> CGFloat {
        lineHeight.isFinite && lineHeight > 0 ? lineHeight * 0.25 : 0
    }

    public static func band(baseline: CGFloat, lineHeight: CGFloat, metrics: LoomLineMetrics) -> (y: CGFloat, height: CGFloat) {
        (baseline - lineHeight + lineHeight * 0.12, lineHeight + (metrics.descent - metrics.leading).rounded(.up))
    }

    public static func lineRects(_ lines: [(frame: CGRect, flush: CGFloat)], width: CGFloat, join: CGFloat,
                                 padding: (side: CGFloat, top: CGFloat, bottom: CGFloat) = (0, 0, 0)) -> [CGRect] {
        var rects = Array(repeating: LoomControlRect(), count: lines.count)
        let data = lines.map { LoomSelectionLine(rect: .init($0.frame), flush: $0.flush) }
        guard loom_selection_lines(data, data.count, width, join, padding.side, padding.top, padding.bottom, &rects) else { return [] }
        return rects.map { CGRect(x: $0.x, y: $0.y, width: $0.width, height: $0.height) }
    }
}
