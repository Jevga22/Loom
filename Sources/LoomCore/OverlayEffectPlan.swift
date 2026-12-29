import CLoomBridge
import Foundation
import LoomGeometry

public struct OverlayEffectPlan: Equatable {
    public struct Flight: Equatable {
        public let from: CGPoint
        public let to: CGPoint
        public let elevation: CGFloat
        public let scale: Double

        public init(from: CGPoint, to: CGPoint, elevation: CGFloat, scale: Double) { (self.from, self.to, self.elevation, self.scale) = (from, to, elevation, scale) }

        fileprivate var raw: LoomOverlayFlight {
            LoomOverlayFlight(ax: from.x, ay: from.y, bx: to.x, by: to.y, elevation: elevation, scale: scale)
        }

        public func pose(at progress: Double) -> (center: CGPoint, scale: CGFloat) {
            let p = loom_overlay_pose(raw, progress, true)
            return (CGPoint(x: p.x, y: p.y), CGFloat(p.scale))
        }
    }

    public let frame: CGRect
    public let duration: Double
    public let flight: Flight?

    private init?(_ start: CGRect?, _ target: CGRect, _ options: LoomOverlayOptions, _ rtl: Bool) {
        let p = loom_overlay_plan(options.bytes, options.bytes.count, LoomControlRect(start ?? .zero), LoomControlRect(target), start != nil, rtl)
        guard p.frame.width > 0 else { return nil }
        frame = p.frame.overlayRect
        duration = p.duration
        let f = p.flight
        flight = start.map { _ in Flight(from: CGPoint(x: f.ax, y: f.ay), to: CGPoint(x: f.bx, y: f.by), elevation: CGFloat(f.elevation), scale: f.scale) }
    }

    public static func play(at target: CGRect, _ options: LoomOverlayOptions, rightToLeft: Bool) -> OverlayEffectPlan? {
        OverlayEffectPlan(nil, target, options, rightToLeft)
    }

    public static func fly(from start: CGRect, to target: CGRect, _ options: LoomOverlayOptions) -> OverlayEffectPlan? {
        OverlayEffectPlan(start, target, options, false)
    }

    public static func limit(for trust: LoomTrust) -> Int { loom_overlay_limit(trust == .app) }

    public func frame(at elapsed: Double) -> CGRect {
        guard let flight else { return frame }
        return loom_overlay_frame(LoomOverlayPlan(frame: LoomControlRect(frame), duration: duration, flight: flight.raw), elapsed).overlayRect
    }
}

private extension LoomControlRect {
    var overlayRect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
}
