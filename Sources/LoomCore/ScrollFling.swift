import CLoomBridge
import LoomBridge

public struct LoomScrollFling {
    private var object: LoomBridgeObject?

    public init() {}

    public var isMoving: Bool { object?.use(loom_fling_moving) == true }

    public mutating func track(dx: Double, dy: Double, at now: Double, handled: Bool = true) {
        object.motion(loom_fling_open)?.use { loom_fling_track($0, dx, dy, now, handled) }
    }

    public func velocity(at now: Double) -> (x: Double, y: Double) {
        guard let point = object?.use({ loom_fling_step($0, now, false) }) else { return (0, 0) }
        return (point.x, point.y)
    }

    public mutating func lift(at now: Double, scale: Double) {
        if object != nil, object.motion(loom_fling_open)?.use({ loom_fling_lift($0, now, scale) }) != true { stop() }
    }

    public mutating func step(at now: Double) -> (dx: Double, dy: Double)? {
        guard object != nil, let point = object.motion(loom_fling_open)?.use({ loom_fling_step($0, now, true) }), point.valid else { return nil }
        return (point.x, point.y)
    }

    public mutating func stop() { object = nil }
}
