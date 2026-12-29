import CLoomBridge
import Foundation
import LoomSIMD

public typealias V3 = SIMD3<Float>
public typealias Quat = simd_quatf

let p3Identity = Quat(ix: 0, iy: 0, iz: 0, r: 1)
let p3MaxMagnitude: Float = 1e12
let p3MaxWorkers = 64

@inline(__always) func p3Valid(_ x: Float) -> Bool { abs(x) <= p3MaxMagnitude }
@inline(__always) func p3Valid(_ v: V3) -> Bool { all(simd_abs(v) .<= V3(repeating: p3MaxMagnitude)) }

@inline(__always) func dot3(_ a: V3, _ b: V3) -> Float { a.x * b.x + a.y * b.y + a.z * b.z }

@inline(__always) func norm3(_ v: V3) -> V3 {
    let l = dot3(v, v).squareRoot()
    return l < 1e-12 ? V3(0, 0, 0) : V3(v.x / l, v.y / l, v.z / l)
}

@inline(__always) func rotate(_ q: Quat, _ v: V3) -> V3 {
    let u = q.imag
    let t = 2 * simd_cross(u, v)
    return v + q.real * t + simd_cross(u, t)
}

public struct P3Transform: Equatable {
    public var p: V3
    public var q: Quat
    public init(p: V3 = .zero, q: Quat = Quat(ix: 0, iy: 0, iz: 0, r: 1)) {
        self.p = p
        self.q = q
    }
}

public enum P3BodyType: UInt8 {
    case `static` = 0
    case kinematic = 1
    case dynamic = 2
}

public enum P3Geometry {
    case sphere(radius: Float)
    case box(halfExtents: V3)
    case capsule(halfHeight: Float, radius: Float)
    case hull(points: [V3])
    case mesh(vertices: [V3], indices: [Int32])
    case heightfield(heights: [Float], rows: Int, columns: Int, cellSize: V3)
}

public enum P3QueryShape {
    case sphere(radius: Float)
    case box(halfExtents: V3)
    case capsule(halfHeight: Float, radius: Float)
}

extension LoomPhysicsCast {
    init(_ shape: P3QueryShape?, _ pose: P3Transform, _ direction: V3, _ mask: UInt32) {
        let p = pose.p, q = pose.q.vector
        self.init()
        self.mask = mask
        position = (p.x, p.y, p.z)
        rotation = (q.x, q.y, q.z, q.w)
        self.direction = (direction.x, direction.y, direction.z)
        switch shape {
        case let .sphere(r): (kind, size) = (0, (r, 0, 0))
        case let .box(h): (kind, size) = (1, (h.x, h.y, h.z))
        case let .capsule(h, r): (kind, size) = (2, (h, r, 0))
        case nil: kind = 3
        }
    }
}

public enum P3JointType: UInt8 {
    case ball = 0
    case hinge = 1
    case fixed = 2
    case slider = 3
    case distance = 4
    case wheel = 5
}

public struct P3BodyDef {
    public var type: P3BodyType = .dynamic
    public var position: V3 = .zero
    public var rotation: Quat = Quat(ix: 0, iy: 0, iz: 0, r: 1)
    public var linearVelocity: V3 = .zero
    public var angularVelocity: V3 = .zero
    public var linearDamping: Float = 0
    public var angularDamping: Float = 0.05
    public var gravityScale: Float = 1
    public var bullet = false
    public var fixedRotation = false
    public var awake = true
    public var sleepEnabled = true
    public var userData: Int32 = 0
    public init(type: P3BodyType = .dynamic, position: V3 = .zero, rotation: Quat = Quat(ix: 0, iy: 0, iz: 0, r: 1)) {
        self.type = type
        self.position = position
        self.rotation = rotation
    }
}

public struct P3ShapeDef {
    public var density: Float = 1
    public var friction: Float = 0.6
    public var restitution: Float = 0
    public var isSensor = false
    public var enableEvents = false
    public var category: UInt32 = 1
    public var mask: UInt32 = 0xFFFF_FFFF
    public var position: V3 = .zero
    public var rotation: Quat = Quat(ix: 0, iy: 0, iz: 0, r: 1)
    public var userData: Int32 = 0
    public init(density: Float = 1, friction: Float = 0.6, restitution: Float = 0, isSensor: Bool = false, enableEvents: Bool = false) {
        self.density = density
        self.friction = friction
        self.restitution = restitution
        self.isSensor = isSensor
        self.enableEvents = enableEvents
    }
}

public struct P3JointDef {
    public var type: P3JointType
    public var bodyA: Int32
    public var bodyB: Int32
    public var worldAnchor: V3?
    public var worldAnchorB: V3?
    public var worldAxis: V3?
    public var localAnchorA = V3.zero
    public var localAnchorB = V3.zero
    public var localAxisA = V3(0, 1, 0)
    public var collideConnected = false
    public var enableLimit = false
    public var lower: Float = 0
    public var upper: Float = 0
    public var enableMotor = false
    public var motorSpeed: Float = 0
    public var maxMotorForce: Float = 0
    public var enableSpring = false
    public var hertz: Float = 0
    public var dampingRatio: Float = 0
    public var length: Float = -1
    public init(type: P3JointType, bodyA: Int32, bodyB: Int32) {
        self.type = type
        self.bodyA = bodyA
        self.bodyB = bodyB
    }
}

public typealias P3Limits = LoomPhysics3DSettingsLimits

extension LoomPhysics3DSettingsLimits: @retroactive Equatable {
    public static let untrusted = loom_physics_limits(0)
    public static let user = loom_physics_limits(1)
    public static let app = loom_physics_limits(2)

    public static func == (lhs: Self, rhs: Self) -> Bool { loom_physics_same_limits(lhs, rhs) }
}

public typealias P3WorldDef = LoomPhysics3DSettings

extension LoomPhysics3DSettings {
    public init() { self = loom_physics_defaults() }

    public init(gravity: V3) {
        self = loom_physics_defaults()
        self.gravity = gravity
    }

    public var gravity: V3 {
        get { V3(acceleration.0, acceleration.1, acceleration.2) }
        set { acceleration = (newValue.x, newValue.y, newValue.z) }
    }

    var validated: Self { loom_physics_validated(self) }
}

public struct P3Watchdog {
    public var enabled = true
    public private(set) var overBudget = 0
    public private(set) var paused = false
    public var clock: (() -> Double)?

    public init() {}

    mutating func update(_ result: LoomPhysicsFrameResult) {
        (overBudget, paused) = (result.over, result.paused)
    }

    public mutating func resume() {
        paused = false
        overBudget = 0
    }
}

public struct P3ContactEvent: Equatable {
    public var shapeA: Int32
    public var shapeB: Int32
    public var bodyA: Int32
    public var bodyB: Int32
    public var point: V3
    public var normal: V3
    public var speed: Float

    public init(shapeA: Int32, shapeB: Int32, bodyA: Int32, bodyB: Int32, point: V3, normal: V3, speed: Float) {
        self.shapeA = shapeA
        self.shapeB = shapeB
        self.bodyA = bodyA
        self.bodyB = bodyB
        self.point = point
        self.normal = normal
        self.speed = speed
    }
}

public struct P3RayHit: Equatable {
    public var shape: Int32
    public var body: Int32
    public var point: V3
    public var normal: V3
    public var fraction: Float

    public init(shape: Int32, body: Int32, point: V3, normal: V3, fraction: Float) {
        self.shape = shape
        self.body = body
        self.point = point
        self.normal = normal
        self.fraction = fraction
    }
}

public typealias P3ShapeCastHit = P3RayHit

public typealias P3Profile = LoomPhysicsProfile

package final class P3HeightSamples {
    package static let patchSide = 32
    package private(set) var heights: [Float]
    package let columns: Int
    package let rows: Int
    let step: Float
    var generation: UInt64 = 0
    var edits: [LoomPhysics3DHeightEdit] = []

    package init(_ heights: [Float], columns: Int, rows: Int, step: Float = 0) {
        guard columns >= 2, rows >= 2,
              columns <= (1 << 21) / rows, heights.count == columns * rows else {
            self.heights = []
            self.columns = 0
            self.rows = 0
            self.step = 0
            return
        }
        self.heights = heights.allSatisfy({ p3Valid($0) }) ? heights : heights.map { p3Valid($0) ? $0 : 0 }
        self.columns = columns
        self.rows = rows
        self.step = step >= 1e-6 && p3Valid(step) ? step : 0
    }

    package func setHeight(_ height: Float, at index: Int) {
        guard heights.indices.contains(index), p3Valid(height) else { return }
        heights[index] = height
        if edits.count >= 4096 {
            edits.removeAll(keepingCapacity: true)
            generation &+= 1
        } else {
            edits.append(.init(index: index, height: height))
        }
    }

    package func patchHeightRanges() -> [SIMD2<Float>] {
        guard columns >= 2, rows >= 2 else { return [] }
        let across = (columns - 2) / Self.patchSide + 1
        let down = (rows - 2) / Self.patchSide + 1
        var values = [Float](repeating: 0, count: across * down * 2)
        guard loom_physics_height_ranges(columns, rows, step, heights, heights.count, &values, values.count) else { return [] }
        return stride(from: 0, to: values.count, by: 2).map { SIMD2(values[$0], values[$0 + 1]) }
    }
}

public enum P3Scenes {
    public struct Random {
        var state: UInt64
        public init(_ seed: UInt64) { state = seed }
        public mutating func next() -> Float {
            state = state &* 6364136223846793005 &+ 1442695040888963407
            return Float(state >> 40) / Float(1 << 24)
        }
        public mutating func range(_ lo: Float, _ hi: Float) -> Float { lo + (hi - lo) * next() }
    }

    @discardableResult
    public static func ground(_ w: P3World, halfSize: Float = 50) -> Int32 {
        w.fixture(P3WireOp.sceneGround, size: halfSize).first ?? -1
    }

    public static func tower(_ w: P3World, height: Int, half: Float = 0.5, x: Float = 0) -> [Int32] {
        guard height >= 0 else { return [] }
        return w.fixture(P3WireOp.sceneTower, count: height, size: half, extra: x)
    }

    public static func pyramid(_ w: P3World, rows: Int, half: Float = 0.5) -> [Int32] {
        guard rows >= 0 else { return [] }
        return w.fixture(P3WireOp.scenePyramid, count: rows, size: half)
    }

    public static func squarePyramid(_ w: P3World, levels: Int, half: Float = 0.5) -> [Int32] {
        guard levels >= 0 else { return [] }
        return w.fixture(P3WireOp.sceneSquarePyramid, count: levels, size: half)
    }

    public static func heightfieldGround(_ w: P3World, cells: Int = 32, size: Float = 40) -> Int32 {
        w.fixture(P3WireOp.sceneHeightfieldGround, count: max(0, cells), size: size).first ?? -1
    }

    public static func walls(_ w: P3World, half: Float, height: Float) {
        _ = w.fixture(P3WireOp.sceneWalls, size: half, extra: height)
    }

    public static func hullPoints(_ rng: inout Random, radius: Float) -> [V3] {
        var pts: [V3] = []
        pts.reserveCapacity(12)
        for _ in 0..<12 {
            let d = norm3(V3(rng.range(-1, 1), rng.range(-1, 1), rng.range(-1, 1)))
            pts.append(d * radius * rng.range(0.7, 1))
        }
        return pts
    }

    public static func mixed(_ w: P3World, count: Int, seed: UInt64 = 7, area: Float = 12) -> [Int32] {
        guard count > 0 else { return [] }
        return w.fixture(P3WireOp.sceneMixed, count: count, size: area, seed: seed)
    }
}
