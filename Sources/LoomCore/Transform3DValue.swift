import LoomGeometry

public extension LoomTransform3D {
    init?(loom v: Value) {
        let list: [Value]
        switch v {
        case let .list(l): list = l
        case let .record(r):
            guard case let .list(l)? = r["matrix"] ?? r["value"] else { return nil }
            list = l
        default: return nil
        }
        let n = list.map { CGFloat($0.asDouble ?? 0) }
        if n.count == 6 {
            self.init(affine: LoomTransform(a: n[0], b: n[1], c: n[2], d: n[3], tx: n[4], ty: n[5]))
            return
        }
        guard n.count == 16 else { return nil }
        self.init(m11: n[0], m12: n[1], m13: n[2], m14: n[3], m21: n[4], m22: n[5], m23: n[6], m24: n[7],
                  m31: n[8], m32: n[9], m33: n[10], m34: n[11], m41: n[12], m42: n[13], m43: n[14], m44: n[15])
    }
}
