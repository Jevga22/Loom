import CLoomBridge
import LoomSIMD

enum P3WireOp {
    static let setProfiling: UInt8 = 0x03

    static let destroyBody: UInt8 = 0x11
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
    static let contactImpulse: UInt8 = 0x57

    static let sceneGround: UInt8 = 0x60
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

@inline(__always) func p3ReadU32(_ bytes: [UInt8], at offset: Int) -> UInt32 {
    let b0 = UInt32(bytes[offset])
    let b1 = UInt32(bytes[offset + 1]) << 8
    let b2 = UInt32(bytes[offset + 2]) << 16
    let b3 = UInt32(bytes[offset + 3]) << 24
    return b0 | b1 | b2 | b3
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
