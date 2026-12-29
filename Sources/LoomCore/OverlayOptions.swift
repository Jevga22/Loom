import CLoomBridge
import Foundation
import LoomGeometry

public enum LoomParabola {
    public static func points(from a: CGPoint, to b: CGPoint, elevation: CGFloat, count: Int = 10) -> [CGPoint] {
        let flight = LoomOverlayFlight(ax: a.x, ay: a.y, bx: b.x, by: b.y, elevation: elevation, scale: 1)
        if count == 10 {
            let p = loom_overlay_path(flight).points
            func point(_ p: LoomOverlayPoint) -> CGPoint { CGPoint(x: p.x, y: p.y) }
            return [point(p.0), point(p.1), point(p.2), point(p.3), point(p.4),
                    point(p.5), point(p.6), point(p.7), point(p.8), point(p.9)]
        }
        return (0..<count).map { i in
            let p = loom_overlay_pose(flight, Double(i) / Double(count - 1), false)
            return CGPoint(x: p.x, y: p.y)
        }
    }
}

public struct LoomOverlayOptions: Equatable {
    public var then: String?
    let bytes: [UInt8]

    public init(_ value: Value) {
        bytes = LoomRustPacket.compactRecord(value)
        if case let .record(fields) = value, let name = fields["then"]?.asString, !name.isEmpty { then = name }
    }

    public static func rect(_ value: Value) -> CGRect? {
        guard let sides = value.asList, sides.count == 4 else { return nil }
        let n = sides.compactMap { $0.asDouble }
        guard n.count == 4, n.allSatisfy(\.isFinite) else { return nil }
        return CGRect(x: n[0], y: n[1], width: n[2], height: n[3])
    }
}
