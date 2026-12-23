import Foundation
import LoomGeometry

extension LoomTransform3D {
    static func scale(_ factor: CGFloat, about pivot: CGPoint) -> LoomTransform3D {
        let scaled = LoomTransform3D.identity.translatedBy(x: pivot.x, y: pivot.y, z: 0).scaledBy(x: factor, y: factor, z: 1)
        return scaled.translatedBy(x: -pivot.x, y: -pivot.y, z: 0)
    }
}

struct PixelPivot: Equatable {
    private(set) var point = CGPoint.zero

    init() {}

    init(size: CGSize, scale: CGFloat) {
        point = CGPoint(x: (size.width / 2 * scale).rounded(.down) / scale, y: (size.height / 2 * scale).rounded(.down) / scale)
    }

    func scaled(_ s: CGFloat) -> LoomTransform3D { .scale(s, about: point) }
}
