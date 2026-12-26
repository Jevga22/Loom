import LoomGeometry

extension VectorContent {
    public static func fit(viewBox box: CGRect, into size: CGSize, align: UInt8, slice: Bool) -> CGAffineTransform {
        var sx = size.width / box.width, sy = size.height / box.height
        var tx: CGFloat = 0, ty: CGFloat = 0
        if align != 0 {
            let k = slice ? max(sx, sy) : min(sx, sy)
            sx = k
            sy = k
            tx = (size.width - box.width * k) * CGFloat((Int(align) - 1) % 3) / 2
            ty = (size.height - box.height * k) * CGFloat((Int(align) - 1) / 3) / 2
        }
        return CGAffineTransform(a: sx, b: 0, c: 0, d: sy, tx: tx - box.minX * sx, ty: ty - box.minY * sy)
    }

    public func fit(_ size: CGSize) -> CGAffineTransform {
        Self.fit(viewBox: CGRect(x: CGFloat(viewBox[0]), y: CGFloat(viewBox[1]), width: CGFloat(viewBox[2]), height: CGFloat(viewBox[3])), into: size, align: align, slice: slice)
    }
}
