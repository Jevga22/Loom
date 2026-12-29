import CLoomBridge
import LoomGeometry

public typealias LoomFireTimerSpark = LoomFireEmber

extension LoomFireEmber: @retroactive Equatable {
    @inlinable public var position: LoomPoint {
        get { LoomPoint(x: x, y: y) }
        set { (x, y) = (newValue.x, newValue.y) }
    }
    public var velocity: LoomPoint { LoomPoint(x: vx, y: vy) }
    @inlinable public func opacity(at time: Double) -> Double { time == self.time ? alpha : loom_fire_opacity(self, time) }
    public static func == (a: Self, b: Self) -> Bool {
        (a.x, a.y, a.vx, a.vy, a.birth, a.lifetime) == (b.x, b.y, b.vx, b.vy, b.birth, b.lifetime)
    }
}

public struct LoomFireTimerSparksSimulation: Sendable {
    public private(set) var particles: [LoomFireTimerSpark] = []
    private var previousTime = Double.nan
    private var birthRemainder = 0.0

    public init() {}

    public mutating func advance(time: Double, head: LoomPoint, angle: Double, random: (UInt32) -> UInt32, speedRandom: () -> UInt32) {
        let step = loom_fire_step(&particles, particles.count, time, previousTime, birthRemainder)
        (previousTime, birthRemainder) = (time, step.remainder)
        particles.removeLast(particles.count - step.kept)
        for _ in 0..<step.births {
            particles.append(loom_fire_ember(time, head.x, head.y, angle, random(140), speedRandom(), random(100)))
        }
    }
}
