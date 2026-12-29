import CLoomBridge
import Foundation
import LoomGeometry

public struct LoomTextPathSpec: Equatable {
    public var rect: CGRect?
    public var radius: CGFloat
    public var offset: CGFloat
    public var speed: CGFloat
    public var inset: CGFloat
    public var centered: Bool
    public var copies: Int
    public var tracking: CGFloat

    public init?(_ value: Value) {
        guard case let .record(r) = value else { return nil }
        if case let .list(l)? = r["rect"], l.count == 4, let x = l[0].asDouble, let y = l[1].asDouble, let w = l[2].asDouble, let h = l[3].asDouble,
           [x, y, w, h].allSatisfy({ abs($0) <= 1_000_000 }), w > 0, h > 0 {
            rect = CGRect(x: x, y: y, width: w, height: h)
        } else {
            rect = nil
        }
        func number(_ key: String) -> CGFloat {
            guard let v = r[key]?.asDouble, v.isFinite else { return 0 }
            return CGFloat(v)
        }
        radius = max(0, number("radius"))
        offset = number("offset")
        speed = max(0, min(10_000, number("speed")))
        inset = number("inset")
        centered = r["anchor"]?.asString == "center"
        copies = max(1, min(8, r["repeat"]?.asInt ?? 1))
        tracking = max(-1000, min(1000, number("tracking")))
    }

    public func sameLayout(as other: LoomTextPathSpec) -> Bool {
        centered == other.centered && copies == other.copies && tracking == other.tracking
    }
}

public struct LoomRoundedRectPath {
    public let rect: CGRect
    public let radius: CGFloat
    public let length: CGFloat

    public init(rect: CGRect, radius: CGFloat) {
        let path = loom_text_path_measure(rect.pathVectorRect, radius)
        self.rect = rect
        self.radius = path.radius
        length = path.length
    }

    public func point(at distance: CGFloat) -> (point: CGPoint, angle: CGFloat) {
        point(at: distance, inset: 0)
    }

    public func point(at distance: CGFloat, inset: CGFloat) -> (point: CGPoint, angle: CGFloat) {
        let at = loom_text_path_place(rect.pathVectorRect, radius, distance, inset)
        return (CGPoint(x: at.point.0, y: at.point.1), at.angle)
    }
}
