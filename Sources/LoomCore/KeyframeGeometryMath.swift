import CLoomBridge
import LoomCoreAnimation
import Foundation

private extension CGRect {
    var vectorRect: LoomVectorRect { LoomVectorRect(x: origin.x, y: origin.y, width: size.width, height: size.height) }
}

private extension CGPoint {
    var vectorPoint: LoomVectorPoint { LoomVectorPoint(x: x, y: y) }
}

package typealias LoomPlanarMatrix = LoomVectorPlanar

extension LoomVectorPlanar {
    package static let identity = LoomPlanarMatrix(m11: 1, m12: 0, m14: 0, m21: 0, m22: 1, m24: 0, m41: 0, m42: 0, m44: 1)
}

public enum LoomKeyframeGeometryMath {
    package static let maxVertices = LoomKeyframeMaskPolicy.vertices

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

    package static func paddedVertices(_ points: [CGPoint], origin: CGPoint, limit: Int = maxVertices) -> [CGPoint] {
        guard limit > 0 else { return [] }
        let input = points.map(\.vectorPoint)
        var fallback = LoomVectorPoint(x: 0, y: 0)
        var output = [LoomVectorPoint](repeating: .init(), count: limit)
        let state = input.isEmpty
            ? loom_vector_pad_vertices(&fallback, 0, origin.vectorPoint, &output, limit)
            : loom_vector_pad_vertices(input, input.count, origin.vectorPoint, &output, limit)
        return state == LOOM_BRIDGE_DONE ? output.map { CGPoint(x: $0.x, y: $0.y) } : []
    }

    package static func polygon(_ rect: CGRect, bounds: CGRect, anchor a: CGPoint, matrix t: LoomPlanarMatrix) -> [CGPoint] {
        var output = [LoomVectorPoint](repeating: .init(), count: 19)
        let count = loom_vector_mask_polygon(rect.vectorRect, bounds.vectorRect, a.vectorPoint, t, &output, output.count)
        return output.prefix(count).map { CGPoint(x: $0.x, y: $0.y) }
    }

    package static func forEachMaskFrame(_ rects: [CGRect], bounds: CGRect, anchor: CGPoint, matrices: [LoomPlanarMatrix], origin: CGPoint, _ body: ([CGPoint]) -> Void) {
        guard !rects.isEmpty, !matrices.isEmpty else { return }
        let rawRects = rects.map(\.vectorRect)
        var output = [LoomVectorPoint](repeating: .init(), count: rects.count * maxVertices)
        guard loom_vector_mask_frames(rawRects, rawRects.count, bounds.vectorRect, anchor.vectorPoint, matrices, matrices.count, origin.vectorPoint, &output, output.count) == LOOM_BRIDGE_DONE else { return }
        var ring = [CGPoint](repeating: .zero, count: maxVertices)
        for frame in 0..<rects.count {
            let base = frame * maxVertices
            for vertex in 0..<maxVertices { ring[vertex] = CGPoint(x: output[base + vertex].x, y: output[base + vertex].y) }
            body(ring)
        }
    }

    package static func conjugated(_ m: LoomPlanarMatrix, pivot: CGPoint, scaleX: CGFloat, scaleY: CGFloat) -> LoomPlanarMatrix {
        loom_sampling_conjugate(m, pivot.x, pivot.y, scaleX, scaleY)
    }
}
