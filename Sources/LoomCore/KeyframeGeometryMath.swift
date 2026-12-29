import CLoomBridge
import LoomCoreAnimation
import Foundation

package typealias LoomPlanarMatrix = LoomVectorPlanar

extension LoomVectorPlanar {
    package static let identity = LoomPlanarMatrix(m11: 1, m12: 0, m14: 0, m21: 0, m22: 1, m24: 0, m41: 0, m42: 0, m44: 1)
}

public enum LoomKeyframeGeometryMath {
    package static func foldsOffset(_ k: LoomKeyframes, _ track: String) -> Bool {
        loom_sampling_property(track, track.utf8.count, k.values[track]?.count ?? -1, k.lists["matrix"]?.count ?? -1) == 0
    }

    public static func maskRects(_ k: LoomKeyframes) -> [CGRect]? {
        guard let frames = k.lists["maskRect"], frames.count >= 2 else { return nil }
        return frames.map { frame in
            let n = (frame.asList ?? []).map { CGFloat($0.asDouble ?? 0) }
            guard n.count == 4 else { return .zero }
            return CGRect(x: n[0], y: n[1], width: n[2], height: n[3]).standardized
        }
    }

    package static func conjugated(_ m: LoomPlanarMatrix, pivot: CGPoint, scaleX: CGFloat, scaleY: CGFloat) -> LoomPlanarMatrix {
        loom_sampling_conjugate(m, pivot.x, pivot.y, scaleX, scaleY)
    }
}
