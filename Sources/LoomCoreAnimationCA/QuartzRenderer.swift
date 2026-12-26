import Foundation
import LoomCore
import LoomCoreAnimation
import QuartzCore

extension CGMutablePath: LoomPathSink {
    public func pathMove(_ point: CGPoint) { move(to: point) }
    public func pathLine(_ point: CGPoint) { addLine(to: point) }
    public func pathCurve(_ point: CGPoint, control1: CGPoint, control2: CGPoint) { addCurve(to: point, control1: control1, control2: control2) }
    public func pathQuad(_ point: CGPoint, control: CGPoint) { addQuadCurve(to: point, control: control) }
    public func pathClose() { closeSubpath() }
}

public extension LoomPathData {
    public static let parsedPathsLimit = 64
    public static let parsedPathMaxBytes = 4096

    public static func path(_ data: String) -> CGPath? {
        guard data.utf8.count <= parsedPathMaxBytes else { return parsePath(data) }
        parsedPathsLock.lock()
        let cached = parsedPaths[data]
        parsedPathsLock.unlock()
        if let cached { return cached }
        guard let parsed = parsePath(data)?.copy() else { return nil }
        parsedPathsLock.lock()
        if parsedPaths.count >= parsedPathsLimit { parsedPaths.removeAll(keepingCapacity: true) }
        parsedPaths[data] = parsed
        parsedPathsLock.unlock()
        return parsed
    }

    static func parsePath(_ data: String) -> CGPath? {
        let path = CGMutablePath()
        return parse(data, into: path) ? path : nil
    }
}

private let parsedPathsLock = NSLock()
private var parsedPaths: [String: CGPath] = [:]

public struct LoomPathOutline: Equatable {
    let widths: [CGFloat]
    let cap: CGLineCap
    let join: CGLineJoin

    public init(widths: [CGFloat], cap: CGLineCap, join: CGLineJoin) {
        self.widths = widths
        self.cap = cap
        self.join = join
    }

    public func path(around path: CGPath) -> CGPath {
        let combined = CGMutablePath()
        for width in widths { combined.addPath(path.copy(strokingWithWidth: width, lineCap: cap, lineJoin: join, miterLimit: 10)) }
        return combined
    }
}

public final class LoomPathMask: CAShapeLayer {
    public var data = ""
    public var outline: LoomPathOutline?
    public override func action(forKey event: String) -> CAAction? { NSNull() }
}

extension LoomCornerRadii {
    public static let all: CACornerMask = [.layerMinXMinYCorner, .layerMaxXMinYCorner, .layerMinXMaxYCorner, .layerMaxXMaxYCorner]

    public var maskedCorners: CACornerMask {
        CACornerMask(rawValue: LoomCornerGeometry(topLeading: topLeading, topTrailing: topTrailing, bottomLeading: bottomLeading, bottomTrailing: bottomTrailing).mask)
    }

    public func path(_ rect: CGRect, inset d: CGFloat = 0) -> CGPath {
        let r = rect.insetBy(dx: d, dy: d)
        let corners = fitted(to: r.size, inset: d)
        let tl = corners.topLeading, tr = corners.topTrailing
        let bl = corners.bottomLeading, br = corners.bottomTrailing
        let p = CGMutablePath()
        p.move(to: CGPoint(x: r.minX + tl, y: r.minY))
        p.addLine(to: CGPoint(x: r.maxX - tr, y: r.minY))
        if tr > 0 { p.addArc(tangent1End: CGPoint(x: r.maxX, y: r.minY), tangent2End: CGPoint(x: r.maxX, y: r.minY + tr), radius: tr) }
        p.addLine(to: CGPoint(x: r.maxX, y: r.maxY - br))
        if br > 0 { p.addArc(tangent1End: CGPoint(x: r.maxX, y: r.maxY), tangent2End: CGPoint(x: r.maxX - br, y: r.maxY), radius: br) }
        p.addLine(to: CGPoint(x: r.minX + bl, y: r.maxY))
        if bl > 0 { p.addArc(tangent1End: CGPoint(x: r.minX, y: r.maxY), tangent2End: CGPoint(x: r.minX, y: r.maxY - bl), radius: bl) }
        p.addLine(to: CGPoint(x: r.minX, y: r.minY + tl))
        if tl > 0 { p.addArc(tangent1End: CGPoint(x: r.minX, y: r.minY), tangent2End: CGPoint(x: r.minX + tl, y: r.minY), radius: tl) }
        p.closeSubpath()
        return p
    }
}
