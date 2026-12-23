import CLoomHost
import Foundation
import LoomGeometry

struct ScrollBend {
    let head: Area
    let edge: Area
    let source: Area
    let fade: Float
    let geometry: [Float]
    let rounded: Bool

    private static let alphas = LoomScrollBendLayout.maskAlphas.map { Float($0) }

    init?(_ size: CGSize, _ t: Affine, _ radii: Radii?) {
        #if os(Android)
        return nil
        #else
        let band = LoomScrollBendLayout.depth - LoomScrollBendLayout.lead
        guard size.width.isFinite, size.height.isFinite,
              size.width >= band, size.height >= band,
              t.isStraight, t.b == 0, t.c == 0,
              t.a.isFinite, t.d.isFinite, t.tx.isFinite, t.ty.isFinite else { return nil }

        let layout = LoomScrollBendLayout(size: size)
        let start = layout.clipFrame.maxY
        let length = CGFloat(layout.strips.count) * layout.stripLength
        guard !layout.strips.isEmpty, length > 0 else { return nil }

        head = t.area(layout.clipFrame)
        edge = t.area(CGRect(x: 0, y: start, width: size.width, height: size.height - start))
        source = t.area(CGRect(x: 0, y: start, width: size.width, height: length))
        fade = Float(Double(LoomScrollBendLayout.fade) * t.d)
        guard !edge.isEmpty, !source.isEmpty, fade.isFinite,
              [head.left, head.top, head.width, head.height, edge.top, edge.height, source.height, source.bottom, source.right]
                .allSatisfy({ Float($0).isFinite }) else { return nil }

        var values = [Float]()
        rounded = radii?.isZero == false
        if let radii, !radii.isZero {
            _ = radii.map { radius in
                values.append(Float(radius * t.magnitude))
                return radius
            }
        } else {
            values = [0, 0, 0, 0]
        }
        guard values.count == 4 else { return nil }

        for strip in layout.strips {
            let m = strip.transform
            for y in [strip.bounds.minY, strip.bounds.maxY] {
                let w = m.m24 * y + m.m44
                guard w.isFinite, w > 0 else { return nil }
                let projected = (m.m22 * y + m.m42) / w
                let offset = layout.edgeFrame.minY + strip.position.y - start
                values.append(Float(Double(offset + projected) * t.d))
                values.append(Float(m.m11 / w))
            }
        }
        guard values.allSatisfy({ $0.isFinite }) else { return nil }
        geometry = values
        #endif
    }

    func finish() -> Bool {
        loom_bend_finish(
            Float(edge.height), fade, Float(head.height),
            geometry, geometry.count, Self.alphas, Self.alphas.count
        )
    }
}
