import CLoomBridge
import Foundation
import LoomGeometry

public enum LoomVectorGeometry {
    public static func uniformScale(a: Double, b: Double, c: Double, d: Double) -> Double? {
        let sx = hypot(a, b), sy = hypot(c, d)
        guard sx > 0, abs(sx - sy) <= sx * 1e-4, abs(a * c + b * d) <= sx * sy * 1e-4 else { return nil }
        return sx
    }

    public static func uniformScale(_ transform: CGAffineTransform) -> CGFloat? {
        uniformScale(a: Double(transform.a), b: Double(transform.b), c: Double(transform.c), d: Double(transform.d)).map { CGFloat($0) }
    }

    public static func strokeReach(width: Double, miterLimit: Double, mitered: Bool) -> Double {
        width / 2 * max(mitered ? miterLimit : 1, 2.0.squareRoot())
    }
}

public extension VectorContent {
    func pathBounds(_ node: VectorNode, at transform: CGAffineTransform = .identity, moves: Bool = false) -> CGRect {
        let part = LoomVectorPathPart(verb: node.verbStart, count: node.verbCount, point: node.pointStart,
                                      a: transform.a, b: transform.b, c: transform.c, d: transform.d,
                                      tx: transform.tx, ty: transform.ty)
        let box = loom_vector_path_bounds(part, verbs, verbs.count, points, points.count, moves)
        guard box.width >= 0 else { return .null }
        return CGRect(x: box.x, y: box.y, width: box.width, height: box.height)
    }

    func objectBounds(_ index: Int, at transform: CGAffineTransform = .identity) -> CGRect {
        let node = nodes[index]
        if !node.group { return pathBounds(node, at: transform) }
        var bounds = CGRect.null
        var child = index + 1
        while child < Int(node.end) {
            let at = self.transform(nodes[child].transform).concatenating(transform)
            bounds = bounds.union(objectBounds(child, at: at))
            child = max(child + 1, Int(nodes[child].end))
        }
        return bounds
    }

    func unitTransform(userSpace: Bool, transform index: Int32, box: () -> CGRect?) -> CGAffineTransform? {
        let own = transform(index)
        if userSpace { return own }
        guard let rect = box(), !rect.isNull, rect.width > 0, rect.height > 0 else { return nil }
        return own.concatenating(CGAffineTransform(a: rect.width, b: 0, c: 0, d: rect.height, tx: rect.minX, ty: rect.minY))
    }

    func gradientTransform(_ gradient: VectorGradient, box: () -> CGRect?) -> CGAffineTransform? {
        unitTransform(userSpace: gradient.userSpace, transform: gradient.transform, box: box)
    }

    func clipTransform(_ index: Int32, of node: Int) -> CGAffineTransform? {
        let clip = clips[Int(index)]
        return unitTransform(userSpace: clip.userSpace, transform: clip.transform) { objectBounds(node) }
    }
}
