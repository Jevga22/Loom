import Foundation
import LoomGeometry

public struct Area: Equatable {
    static let everywhere = Area(left: -.infinity, top: -.infinity, right: .infinity, bottom: .infinity)

    var left: Double, top: Double, right: Double, bottom: Double

    public init(left: Double, top: Double, right: Double, bottom: Double) {
        (self.left, self.top, self.right, self.bottom) = (left, top, right, bottom)
    }

    public init(_ r: CGRect) {
        let x = r.origin.x.native, y = r.origin.y.native, w = r.size.width.native, h = r.size.height.native
        (left, right) = w < 0 ? (x + w, x) : (x, x + w)
        (top, bottom) = h < 0 ? (y + h, y) : (y, y + h)
    }

    var width: Double { right - left }
    var height: Double { bottom - top }
    var rect: CGRect { CGRect(x: left, y: top, width: width, height: height) }
}

public struct Affine: Equatable {
    var a = 1.0, b = 0.0, c = 0.0, d = 1.0, tx = 0.0, ty = 0.0

    static func translation(_ x: Double, _ y: Double) -> Affine { Affine(tx: x, ty: y) }
    static func scale(_ x: Double, _ y: Double) -> Affine { Affine(a: x, d: y) }
    static func rotation(_ angle: Double) -> Affine { Affine(a: cos(angle), b: sin(angle), c: -sin(angle), d: cos(angle)) }

    public func then(_ t: Affine) -> Affine {
        Affine(a: a * t.a + b * t.c, b: a * t.b + b * t.d, c: c * t.a + d * t.c, d: c * t.b + d * t.d,
               tx: tx * t.a + ty * t.c + t.tx, ty: tx * t.b + ty * t.d + t.ty)
    }

    public func apply(_ x: Double, _ y: Double) -> (x: Double, y: Double) { (a * x + c * y + tx, b * x + d * y + ty) }

    public func apply(_ p: CGPoint) -> CGPoint {
        let q = apply(Double(p.x), Double(p.y))
        return CGPoint(x: q.x, y: q.y)
    }

    var isEven: Bool { abs(b) < 1e-9 && abs(c) < 1e-9 && a > 0 && abs(a - d) <= a * 1e-4 }
    var isMirrored: Bool { a * d < b * c }
    var magnitude: Double { abs(a * d - b * c).squareRoot() }

    var zoom: Double? {
        guard a > 1e-3, abs(a - d) < 1e-6, abs(b) < 1e-6, abs(c) < 1e-6 else { return nil }
        return abs(a - 1) < 1e-6 ? 1 : a
    }

    public var inverse: Affine? {
        let k = a * d - b * c
        guard abs(k) > 1e-12 else { return nil }
        return Affine(a: d / k, b: -b / k, c: -c / k, d: a / k, tx: (c * ty - d * tx) / k, ty: (b * tx - a * ty) / k)
    }

    func area(_ r: CGRect) -> Area {
        let r = Area(r)
        if b == 0, c == 0, a >= 0, d >= 0 { return Area(left: a * r.left + tx, top: d * r.top + ty, right: a * r.right + tx, bottom: d * r.bottom + ty) }
        let p = apply(r.left, r.top), q = apply(r.right, r.top), u = apply(r.left, r.bottom), v = apply(r.right, r.bottom)
        return Area(left: min(p.x, q.x, u.x, v.x), top: min(p.y, q.y, u.y, v.y), right: max(p.x, q.x, u.x, v.x), bottom: max(p.y, q.y, u.y, v.y))
    }

    public func bounds(_ r: CGRect) -> CGRect { area(r).rect }
}

extension Affine {
    init(flat t: LoomTransform) {
        self.init(a: Double(t.a), b: Double(t.b), c: Double(t.c), d: Double(t.d), tx: Double(t.tx), ty: Double(t.ty))
    }
}
