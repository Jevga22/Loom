import CLoomBridge
import LoomSIMD

enum P3WireOp {
    static let setProfiling: UInt8 = 0x03

    static let destroyBody: UInt8 = 0x11
    static let setMass: UInt8 = 0x12
    static let setTransform: UInt8 = 0x13
    static let setLinearVelocity: UInt8 = 0x14
    static let setAngularVelocity: UInt8 = 0x15
    static let applyLinearImpulse: UInt8 = 0x16
    static let applyAngularImpulse: UInt8 = 0x17
    static let applyForce: UInt8 = 0x18
    static let applyTorque: UInt8 = 0x19
    static let wake: UInt8 = 0x1A
    static let sleep: UInt8 = 0x1B


    static let destroyJoint: UInt8 = 0x31
    static let setMotorSpeed: UInt8 = 0x32

    static let hingeAngle: UInt8 = 0x54
    static let sliderTranslation: UInt8 = 0x55
    static let memoryReport: UInt8 = 0x56
    static let contactImpulse: UInt8 = 0x57

    static let sceneGround: UInt8 = 0x60
    static let sceneTower: UInt8 = 0x61
    static let scenePyramid: UInt8 = 0x62
    static let sceneSquarePyramid: UInt8 = 0x63
    static let sceneHeightfieldGround: UInt8 = 0x64
    static let sceneWalls: UInt8 = 0x65
    static let sceneMixed: UInt8 = 0x66
}

extension SIMD3<Float> {
    var coordinates: (Float, Float, Float) { (x, y, z) }
}

extension SIMD4<Float> {
    var coordinates: (Float, Float, Float, Float) { (x, y, z, w) }
}

extension LoomPhysics3DEdit {
    init(_ kind: UInt8, _ target: Int32 = 0, _ value: V3 = .zero, point: V3? = nil, other: Int32 = 0) {
        self.init(target: target, other: other, value: value.coordinates, extra: SIMD4(point ?? .zero, 0).coordinates,
                  kind: kind, hasPoint: point == nil ? 0 : 1, hasMass: 0, hasInertia: 0)
    }
}

extension P3BodyDef {
    var input: LoomPhysics3DBody {
        LoomPhysics3DBody(position: position.coordinates, rotation: rotation.vector.coordinates,
                        velocity: linearVelocity.coordinates, spin: angularVelocity.coordinates,
                        linearDamping: linearDamping, angularDamping: angularDamping, gravityScale: gravityScale,
                        userData: userData, kind: type.rawValue, bullet: bullet, fixed: fixedRotation, awake: awake, sleep: sleepEnabled)
    }
}

extension P3JointDef {
    var input: LoomPhysics3DJoint {
        LoomPhysics3DJoint(a: bodyA, b: bodyB, anchor: (worldAnchor ?? .zero).coordinates,
                         anchorB: (worldAnchorB ?? .zero).coordinates, axis: (worldAxis ?? .zero).coordinates,
                         localA: localAnchorA.coordinates, localB: localAnchorB.coordinates, localAxis: localAxisA.coordinates,
                         lower: lower, upper: upper, speed: motorSpeed, force: maxMotorForce, hertz: hertz,
                         damping: dampingRatio, length: length, kind: type.rawValue, hasAnchor: worldAnchor != nil,
                         hasAnchorB: worldAnchorB != nil, hasAxis: worldAxis != nil, collide: collideConnected,
                         limit: enableLimit, motor: enableMotor, spring: enableSpring)
    }
}

extension P3ShapeDef {
    var input: LoomPhysics3DCollider {
        LoomPhysics3DCollider(position: position.coordinates, rotation: rotation.vector.coordinates, size: (0, 0, 0),
                            density: density, friction: friction, restitution: restitution, category: category, mask: mask,
                            userData: userData, rows: 0, columns: 0, values: 0, indices: 0, kind: 0, sensor: isSensor ? 1 : 0,
                            events: enableEvents ? 1 : 0)
    }
}

struct P3ShapeInputs {
    var values = [Float]()
    var indices = [Int32]()

    mutating func shape(_ geometry: P3Geometry, _ def: P3ShapeDef) -> LoomPhysics3DCollider {
        var c = def.input
        let start = values.count
        switch geometry {
        case let .sphere(r): c.size = (r, 0, 0)
        case let .box(h): (c.kind, c.size) = (1, h.coordinates)
        case let .capsule(h, r): (c.kind, c.size) = (2, (h, r, 0))
        case let .hull(v), let .mesh(v, _):
            c.kind = 3
            values.reserveCapacity(start + 3 * v.count)
            for p in v { values.append(contentsOf: [p.x, p.y, p.z]) }
            if case let .mesh(_, faces) = geometry {
                c.kind = 4
                c.indices = UInt32(faces.count)
                indices.append(contentsOf: faces)
            }
        case let .heightfield(h, rows, columns, cell):
            (c.kind, c.size) = (5, cell.coordinates)
            (c.rows, c.columns) = (UInt32(max(0, rows)), UInt32(max(0, columns)))
            values.append(contentsOf: h)
        }
        c.values = UInt32(values.count - start)
        return c
    }
}

struct P3WireReader {
    let bytes: [UInt8]
    var pos: Int
    let end: Int

    init(_ bytes: [UInt8], start: Int = 0, end: Int? = nil) {
        self.bytes = bytes
        self.pos = start
        self.end = min(end ?? bytes.count, bytes.count)
    }

    @inline(__always) mutating func u8() -> UInt8 {
        guard pos < end else { return 0 }
        let v = bytes[pos]
        pos += 1
        return v
    }

    @inline(__always) mutating func bool() -> Bool {
        u8() != 0
    }

    @inline(__always) mutating func u32() -> UInt32 {
        guard pos + 4 <= end else { pos = end; return 0 }
        let value = p3ReadU32(bytes, at: pos)
        pos += 4
        return value
    }

    @inline(__always) mutating func i32() -> Int32 {
        Int32(bitPattern: u32())
    }

    @inline(__always) mutating func u64() -> UInt64 {
        let lo = UInt64(u32())
        let hi = UInt64(u32())
        return lo | (hi << 32)
    }

    @inline(__always) mutating func f32() -> Float {
        Float(bitPattern: u32())
    }

    @inline(__always) mutating func v3() -> V3 {
        V3(f32(), f32(), f32())
    }

    mutating func optionalString() -> String? {
        let n = Int(u32())
        guard n > 0, pos + n <= end else { return nil }
        let s = String(decoding: bytes[pos..<(pos + n)], as: UTF8.self)
        pos += n
        return s
    }

    mutating func contactEvent() -> P3ContactEvent {
        P3ContactEvent(shapeA: i32(), shapeB: i32(), bodyA: i32(), bodyB: i32(), point: v3(), normal: v3(), speed: f32())
    }

}

@inline(__always) func p3ReadU32(_ bytes: [UInt8], at offset: Int) -> UInt32 {
    let b0 = UInt32(bytes[offset])
    let b1 = UInt32(bytes[offset + 1]) << 8
    let b2 = UInt32(bytes[offset + 2]) << 16
    let b3 = UInt32(bytes[offset + 3]) << 24
    return b0 | b1 | b2 | b3
}

@inline(__always) func p3ReadI32(_ bytes: [UInt8], at offset: Int) -> Int32 {
    Int32(bitPattern: p3ReadU32(bytes, at: offset))
}

@inline(__always) func p3ReadF32(_ bytes: [UInt8], at offset: Int) -> Float {
    Float(bitPattern: p3ReadU32(bytes, at: offset))
}

@inline(__always) func p3ReadV3(_ bytes: [UInt8], at offset: Int) -> V3 {
    V3(p3ReadF32(bytes, at: offset), p3ReadF32(bytes, at: offset + 4), p3ReadF32(bytes, at: offset + 8))
}

@inline(__always) func p3ReadQuat(_ bytes: [UInt8], at offset: Int) -> Quat {
    Quat(vector: SIMD4(p3ReadF32(bytes, at: offset), p3ReadF32(bytes, at: offset + 4), p3ReadF32(bytes, at: offset + 8), p3ReadF32(bytes, at: offset + 12)))
}

enum P3FFI {
    static func finish(_ handle: UInt64, _ expected: Int, _ out: inout [UInt8]) -> Int {
        var length = expected
        guard length > out.count else { return length }
        let needed = max(length, out.count * 2)
        out.append(contentsOf: repeatElement(0, count: needed - out.count))
        let rc = loom_physics_world_read_out(handle, &out, out.count, &length)
        return rc == Int32(LOOM_PHYSICS_OK) ? length : 0
    }
}
