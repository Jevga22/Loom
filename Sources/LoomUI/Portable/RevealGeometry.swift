import LoomCore
import Foundation
import LoomCoreAnimation

public struct LoomRevealGeometry: Equatable {
    public var viewport: CGFloat, insetTop: CGFloat, insetBottom: CGFloat, contentHeight: CGFloat, scale: CGFloat

    public init(viewport: CGFloat, insetTop: CGFloat, insetBottom: CGFloat, contentHeight: CGFloat, scale: CGFloat) {
        (self.viewport, self.insetTop, self.insetBottom, self.contentHeight, self.scale) = (viewport, insetTop, insetBottom, contentHeight, scale)
    }

    public func centeredOffset(rowY: CGFloat, rowHeight: CGFloat) -> CGFloat? {
        let height = CGFloat.maximum(viewport - insetBottom, 0), document = contentHeight - insetTop - insetBottom
        guard !(document < height) else { return nil }
        let start = rowY - insetTop
        let raw = rowHeight > height ? start : start + rowHeight > height / 2 ? start - ((height - rowHeight) / 2 * scale).rounded(.down) / scale : 0
        let y = CGFloat.minimum(CGFloat.minimum(CGFloat.maximum(raw, -insetTop), document - height).rounded(), document - viewport + insetBottom)
        let target = min(max(0, y + insetTop), CGFloat.maximum(contentHeight - viewport, 0))
        return target.isNaN ? nil : target
    }
}

struct LoomRevealCurveMath: Equatable {
    static let far = LoomRevealCurveMath(x1: 0.5, y1: 1.0 + 0.4 / 3.0, x2: 1.0, y2: 1.0)
    let x1: Double, y1: Double, x2: Double, y2: Double

    func progress(_ t: Double) -> Double { LoomAnimationTiming.bezier(x1, y1, x2, y2, t) }
}
