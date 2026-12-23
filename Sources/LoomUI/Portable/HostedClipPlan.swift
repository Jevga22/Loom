import Foundation
import LoomCore

struct HostedClipPlan {
    enum Clip {
        case bounds
        case viewport
    }

    struct Shape: Equatable {
        let rect: CGRect
        let radius: CGFloat
    }

    let frame: CGRect
    let flipsY: Bool
    let overflows: Bool
    private var count = 0
    private var rounded: Shape?
    private var smooth: Shape?

    init(frame: CGRect, flipsY: Bool, overflows: Bool) {
        self.frame = frame
        self.flipsY = flipsY
        self.overflows = overflows
    }

    static func clip(of e: Element, viewports: Bool) -> Clip? {
        if viewports, e.kind == .hscroll, !e.style.pager { return .viewport }
        return e.style.clip ? .bounds : nil
    }

    static func radius(_ maximum: CGFloat, in size: CGSize, unlimited: Bool) -> CGFloat {
        unlimited ? maximum : min(maximum, min(size.width, size.height) / 2)
    }

    var continuous: Shape? { count == 1 ? smooth : nil }

    func place(_ rect: CGRect) -> (origin: CGPoint, scaleY: CGFloat) {
        (CGPoint(x: rect.minX - frame.minX, y: flipsY ? frame.maxY - rect.minY : rect.minY - frame.minY), flipsY ? -1 : 1)
    }

    mutating func addPath() { count += 1 }

    mutating func addBounds(_ rect: CGRect, radius: CGFloat, uniform: Bool, continuous: Bool) -> CGRect? {
        guard overflows || !covers(rect, radius: radius) else { return nil }
        var local = rect.offsetBy(dx: -frame.minX, dy: -frame.minY)
        if flipsY { local.origin.y = frame.height - local.maxY }
        count += 1
        rounded = uniform ? Shape(rect: local, radius: radius) : nil
        smooth = overflows && uniform && radius > 0 && continuous && count == 1 ? Shape(rect: local, radius: radius) : nil
        return local
    }

    private func covers(_ rect: CGRect, radius: CGFloat) -> Bool {
        rect.insetBy(dx: radius, dy: 0).contains(frame) || rect.insetBy(dx: 0, dy: radius).contains(frame)
    }

    func isDrawn(byCornerRadius cornerRadius: CGFloat) -> Bool {
        guard count == 1, !overflows, let rounded else { return false }
        return abs(cornerRadius - rounded.radius) < 0.5 && abs(rounded.rect.minX) < 0.5 && abs(rounded.rect.minY) < 0.5
            && abs(rounded.rect.width - frame.width) < 0.5 && abs(rounded.rect.height - frame.height) < 0.5
    }
}
