import LoomCore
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

    fileprivate static func number(_ value: Value?) -> CGFloat? { value?.asDouble.map { CGFloat($0) } }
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

public struct LoomCornerRadii: Hashable {
    public var topLeading: CGFloat = 0, topTrailing: CGFloat = 0, bottomLeading: CGFloat = 0, bottomTrailing: CGFloat = 0
    public var continuous = false
    public var drawn = false
    public var masked = false
    public var clampsToBounds = true

    public init() {}

    public init?(_ v: Value, fallback: CGFloat) {
        guard case let .record(r) = v else { return nil }
        continuous = r["curve"]?.text == "continuous"
        drawn = r["curve"]?.text == "drawn"
        masked = r["curve"]?.text == "path"
        clampsToBounds = r["clamp"] != .bool(false)
        let all = LoomPathData.number(r["all"]) ?? fallback
        topLeading = max(0, LoomPathData.number(r["topLeading"]) ?? all)
        topTrailing = max(0, LoomPathData.number(r["topTrailing"]) ?? all)
        bottomLeading = max(0, LoomPathData.number(r["bottomLeading"]) ?? all)
        bottomTrailing = max(0, LoomPathData.number(r["bottomTrailing"]) ?? all)
    }

    public static let all: CACornerMask = [.layerMinXMinYCorner, .layerMaxXMinYCorner, .layerMinXMaxYCorner, .layerMaxXMaxYCorner]

    public var uniform: CGFloat? {
        var value: CGFloat = 0
        for r in [topLeading, topTrailing, bottomLeading, bottomTrailing] where r > 0 {
            if value > 0 && r != value { return nil }
            value = r
        }
        return value
    }

    public var maskedCorners: CACornerMask {
        var m: CACornerMask = []
        if topLeading > 0 { m.insert(.layerMinXMinYCorner) }
        if topTrailing > 0 { m.insert(.layerMaxXMinYCorner) }
        if bottomLeading > 0 { m.insert(.layerMinXMaxYCorner) }
        if bottomTrailing > 0 { m.insert(.layerMaxXMaxYCorner) }
        return m
    }

    public func path(_ rect: CGRect, inset d: CGFloat = 0) -> CGPath {
        let r = rect.insetBy(dx: d, dy: d)
        let limit = min(r.width, r.height) / 2
        func c(_ v: CGFloat) -> CGFloat { masked ? max(0, v - d) : max(0, min(v - d, limit)) }
        var tl = c(topLeading), tr = c(topTrailing), bl = c(bottomLeading), br = c(bottomTrailing)
        if masked {
            func fit(_ side: CGFloat, _ a: CGFloat, _ b: CGFloat) -> CGFloat { a + b > side ? max(0, side) / (a + b) : 1 }
            let k = min(fit(r.width, tl, tr), fit(r.width, bl, br), fit(r.height, tl, bl), fit(r.height, tr, br))
            tl *= k; tr *= k; bl *= k; br *= k
        }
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
