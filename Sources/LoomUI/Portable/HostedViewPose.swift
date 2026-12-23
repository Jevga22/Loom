import Foundation
import LoomGeometry

extension LoomTransform3D {
    func hostedViewPose(anchor: CGPoint, isFlipped: Bool) -> LoomTransform3D {
        if isIdentity { return self }
        var pose = LoomTransform3D.identity.translatedBy(x: anchor.x, y: anchor.y, z: 0)
            .concatenating(self)
            .concatenating(LoomTransform3D.identity.translatedBy(x: -anchor.x, y: -anchor.y, z: 0))
        if !isFlipped {
            let flip = LoomTransform3D.identity.scaledBy(x: 1, y: -1, z: 1)
            pose = flip.concatenating(pose).concatenating(flip)
        }
        pose.m13 = 0
        pose.m23 = 0
        pose.m33 = 1
        pose.m43 = 0
        return pose
    }
}
