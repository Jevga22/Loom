import CLoomBridge
import Foundation
import LoomSIMD

public typealias V3 = SIMD3<Float>
public typealias Quat = simd_quatf

let p3Identity = Quat(ix: 0, iy: 0, iz: 0, r: 1)
let p3MaxMagnitude: Float = 1e12

@inline(__always) func p3Valid(_ x: Float) -> Bool { abs(x) <= p3MaxMagnitude }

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

public enum P3QueryShape {
    case sphere(radius: Float)
    case box(halfExtents: V3)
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
        case nil: kind = 3
        }
    }
}

public enum P3JointType: UInt8 {
    case ball = 0
    case hinge = 1
    case fixed = 2
}

public typealias P3BodyDef = LoomPhysics3DBody

extension LoomPhysics3DBody {
    public init() { self.init(type: .dynamic) }

    public init(type: P3BodyType = .dynamic, position: V3 = .zero) {
        self.init(position: position.coordinates, rotation: (0, 0, 0, 1), velocity: (0, 0, 0), spin: (0, 0, 0),
                  linearDamping: 0, angularDamping: 0.05, gravityScale: 1, userData: 0,
                  kind: type.rawValue, bullet: false, fixed: false, awake: true, sleep: true)
    }
}

public typealias P3ShapeDef = LoomPhysics3DCollider

extension LoomPhysics3DCollider {
    public init() { self.init(enableEvents: false) }

    public init(density: Float = 1, friction: Float = 0.6, restitution: Float = 0, isSensor: Bool = false,
                enableEvents: Bool, category: UInt32 = 1, mask: UInt32 = .max, position: V3 = .zero) {
        self.init(position: position.coordinates, rotation: (0, 0, 0, 1), size: (0, 0, 0),
                  density: density, friction: friction, restitution: restitution, category: category, mask: mask,
                  userData: 0, rows: 0, columns: 0, values: 0, indices: 0, kind: 0, sensor: isSensor ? 1 : 0,
                  events: enableEvents ? 1 : 0)
    }
}

public typealias P3JointDef = LoomPhysics3DJoint

extension LoomPhysics3DJoint {
    public init(type: P3JointType, bodyA: Int32, bodyB: Int32) {
        self.init()
        (kind, a, b) = (type.rawValue, bodyA, bodyB)
        localAxis = (0, 1, 0)
        length = -1
    }

    public var worldAnchor: V3? {
        get { hasAnchor ? V3(anchor.0, anchor.1, anchor.2) : nil }
        set {
            hasAnchor = newValue != nil
            anchor = (newValue ?? .zero).coordinates
        }
    }
}

public typealias P3Limits = LoomPhysics3DSettingsLimits

extension LoomPhysics3DSettingsLimits {
    public static let untrusted = loom_physics_limits(0)
    public static let user = loom_physics_limits(1)
    public static let app = loom_physics_limits(2)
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

public typealias P3ContactEvent = LoomPhysics3DContact

extension LoomPhysics3DContact {
    var point: V3 { V3(location.0, location.1, location.2) }
    var normal: V3 { V3(direction.0, direction.1, direction.2) }
}

public struct P3RayHit: Equatable {
    public var shape: Int32
    public var body: Int32
    public var point: V3
    public var normal: V3
    public var fraction: Float
}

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

    public static func mixed(_ w: P3World, count: Int, seed: UInt64 = 7, area: Float = 12) -> [Int32] {
        guard count > 0 else { return [] }
        return w.fixture(P3WireOp.sceneMixed, count: count, size: area, seed: seed)
    }
}
