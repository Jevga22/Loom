import CLoomBridge
import LoomBridge
import Foundation
import LoomSIMD

final class P3HeightfieldLink {
    let samples: P3HeightSamples
    var syncedGeneration: UInt64
    var syncedEditCount: Int

    init(samples: P3HeightSamples) {
        self.samples = samples
        self.syncedGeneration = samples.generation
        self.syncedEditCount = samples.edits.count
    }
}

struct P3SnapTouching {
    var bodyA: Int32
    var bodyB: Int32
    var normal: V3
    var point: V3
    var impulse: Float
    var anyAwake: Bool
}

public final class P3World {
    let handle: UInt64
    private var _def: P3WorldDef
    private var _profiling = false
    public var profile: P3Profile { snapshot.counts.profile }
    public var watchdog = P3Watchdog()

    private var pending: [LoomPhysics3DEdit] = []
    private var snapBuf = [UInt8](repeating: 0, count: 1024)
    private var snapLen = 0
    var scratchOut = [UInt8](repeating: 0, count: 1024)
    var snapDirty = true
    private(set) var snapshotCount = 0
    private var totalsStale = false
    private var awakeStale = false
    private var commandedAt: [Int] = []

    private var snapshot = LoomPhysicsSnapshot()
    private var snapLastAdmissionError: String?
    private var eventsDecoded = true
    private var touchingDecoded = true
    private var cachedBeginEvents: [P3ContactEvent] = []
    private var cachedBeginImpulses: [Float] = []
    private var cachedEndEvents: [P3ContactEvent] = []
    private var cachedSensorBeginEvents: [P3ContactEvent] = []
    private var cachedSensorEndEvents: [P3ContactEvent] = []
    private var cachedTouching: [P3SnapTouching] = []

    private var heightfieldLinks: [Int32: P3HeightfieldLink] = [:]

    public var def: P3WorldDef {
        get { _def }
        set {
            _def = newValue.validated
            modifyWorld { loom_physics_configure($0, _def) }
        }
    }

    public var profiling: Bool {
        get { _profiling }
        set {
            _profiling = newValue
            queue(.init(P3WireOp.setProfiling, newValue ? 1 : 0))
        }
    }

    public init(_ def: P3WorldDef = P3WorldDef()) {
        _def = def.validated
        handle = loom_physics_start(_def)
    }

    deinit {
        if handle != 0 { _ = loom_physics_world_destroy(handle) }
    }

    private func queue(_ edit: LoomPhysics3DEdit) {
        pending.append(edit)
        snapDirty = true
    }

    private func queueBody(_ kind: UInt8, _ body: Int32, _ vector: V3 = .zero, point: V3? = nil, wakesOthers: Bool = false) {
        pending.append(.init(kind, body, vector, point: point))
        totalsStale = true
        if wakesOthers { awakeStale = true }
        guard body >= 0, Int(body) < snapshot.bodies.count else { return }
        if commandedAt.count < snapshot.bodies.count {
            commandedAt.append(contentsOf: repeatElement(-1, count: snapshot.bodies.count - commandedAt.count))
        }
        commandedAt[Int(body)] = snapshotCount
    }

    private func isStale(_ body: Int32) -> Bool {
        body >= 0 && Int(body) < commandedAt.count && commandedAt[Int(body)] == snapshotCount
    }

    private func send(_ query: LoomPhysics3DEdit? = nil) -> Int {
        if let query { pending.append(query) }
        let length = loom_physics_edits(handle, pending, pending.count, &scratchOut, scratchOut.count)
        pending.removeAll(keepingCapacity: true)
        return P3FFI.finish(handle, length, &scratchOut)
    }

    private func flush() {
        if !pending.isEmpty { _ = send() }
    }

    package func modifyWorld<R>(_ update: (UInt64) -> R) -> R {
        flush()
        snapDirty = true
        return update(handle)
    }

    private func askNumber(_ kind: UInt8, _ id: Int32, _ other: Int32 = 0) -> Float {
        let len = send(.init(kind, id, other: other))
        guard len >= 8 else { return 0 }
        var r = P3WireReader(scratchOut, start: 4, end: len)
        return r.f32()
    }

    private func ensureSnapshot() {
        if snapDirty || totalsStale { refresh() }
    }

    private func refresh(_ dt: Float? = nil, substeps: Int = 0) {
        let sleeping = dt != nil && snapshot.counts.sleeping != 0 && !snapDirty && !totalsStale && pending.isEmpty
        let request = LoomPhysicsFrameRequest(elapsed: dt ?? 0, substeps: substeps,
            measurement: dt != nil && watchdog.enabled ? watchdog.clock?() ?? .nan : .nan,
            budget: _def.limits.stepBudgetMs, limit: _def.limits.watchdogSteps, over: watchdog.overBudget,
            enabled: watchdog.enabled, sleeping: sleeping, tick: dt != nil)
        func read(_ output: inout [UInt8]) -> LoomPhysicsFrameResult {
            let result = loom_physics_refresh(handle, pending, pending.count, request, &output, output.count)
            guard result.length > 0, P3FFI.finish(handle, result.length, &output) == result.length else { return .init() }
            var reader = P3WireReader(output, start: result.snapshot.message, end: result.length)
            snapLastAdmissionError = result.snapshot.message > 0 ? reader.optionalString() : nil
            return result
        }
        let frame = sleeping ? read(&scratchOut) : read(&snapBuf)
        pending.removeAll(keepingCapacity: true)
        if dt != nil { watchdog.update(frame) }
        if sleeping {
            snapshot.counts = frame.snapshot.counts
            resetEvents()
            snapDirty = snapshot.counts.sleeping == 0
            return
        }
        snapshot = frame.snapshot
        snapLen = frame.length
        (snapDirty, totalsStale, awakeStale) = (false, false, false)
        snapshotCount += 1
        (eventsDecoded, touchingDecoded) = (false, false)
    }

    private func resetEvents() {
        cachedBeginEvents.removeAll(keepingCapacity: true)
        cachedBeginImpulses.removeAll(keepingCapacity: true)
        cachedEndEvents.removeAll(keepingCapacity: true)
        cachedSensorBeginEvents.removeAll(keepingCapacity: true)
        cachedSensorEndEvents.removeAll(keepingCapacity: true)
        eventsDecoded = true
    }

    private func ensureEventsDecoded() {
        ensureSnapshot()
        guard !eventsDecoded else { return }
        resetEvents()
        guard snapshot.events > 0 else { return }
        var r = P3WireReader(snapBuf, start: snapshot.events, end: snapLen)
        let bc = Int(r.u32())
        for _ in 0..<bc {
            cachedBeginEvents.append(r.contactEvent())
            cachedBeginImpulses.append(r.f32())
        }
        let ec = Int(r.u32())
        for _ in 0..<ec {
            cachedEndEvents.append(r.contactEvent())
        }
        let sbc = Int(r.u32())
        for _ in 0..<sbc {
            cachedSensorBeginEvents.append(r.contactEvent())
            _ = r.bool()
        }
        let sec = Int(r.u32())
        for _ in 0..<sec {
            cachedSensorEndEvents.append(r.contactEvent())
            _ = r.bool()
        }
    }

    private func ensureTouchingDecoded() {
        ensureSnapshot()
        guard !touchingDecoded else { return }
        touchingDecoded = true
        cachedTouching.removeAll(keepingCapacity: true)
        guard snapshot.touching > 0 else { return }
        var r = P3WireReader(snapBuf, start: snapshot.touching, end: snapLen)
        let n = Int(r.u32())
        for _ in 0..<n {
            cachedTouching.append(P3SnapTouching(
                bodyA: r.i32(),
                bodyB: r.i32(),
                normal: r.v3(),
                point: r.v3(),
                impulse: r.f32(),
                anyAwake: r.bool()
            ))
        }
    }

    @inline(__always) private func bodyOffset(_ body: Int32) -> Int? {
        if snapDirty || isStale(body) { ensureSnapshot() }
        return snapshot.bodies.offset(body)
    }

    @inline(__always) private func activeOffset(_ table: LoomPhysicsTable, _ id: Int32) -> Int? {
        guard let offset = table.offset(id), snapBuf[offset] & 1 != 0 else { return nil }
        return offset
    }

    @inline(__always) private func shapeOffset(_ shape: Int32) -> Int? {
        ensureSnapshot()
        return activeOffset(snapshot.shapes, shape)
    }

    @inline(__always) private func jointOffset(_ joint: Int32) -> Int? {
        ensureSnapshot()
        return activeOffset(snapshot.joints, joint)
    }

    private var totals: LoomPhysicsCounts {
        ensureSnapshot()
        return snapshot.counts
    }

    public var stepCount: Int { totals.steps }
    public var awakeBodyCount: Int { totals.awake }
    public var bodyCount: Int { totals.bodies }
    public var contactCount: Int { totals.contacts }
    public var touchingContactCount: Int { totals.touching }
    public var isSleeping: Bool { totals.sleeping != 0 }

    public var lastAdmissionError: String? {
        ensureSnapshot()
        return snapLastAdmissionError
    }

    public var jointCount: Int {
        if snapDirty { ensureSnapshot() }
        return snapshot.counts.joints
    }

    public var memoryReport: [(String, Int)] {
        let len = send(.init(P3WireOp.memoryReport))
        guard len >= 8 else { return [] }
        var r = P3WireReader(scratchOut, start: 4, end: len)
        let n = Int(r.u32())
        var out: [(String, Int)] = []
        out.reserveCapacity(n)
        for _ in 0..<n {
            out.append((r.optionalString() ?? "", Int(r.u64())))
        }
        return out
    }

    public var memoryBytes: Int {
        memoryReport.reduce(0) { $0 + $1.1 }
    }

    @discardableResult
    public func createBody(_ d: P3BodyDef) -> Int32 {
        modifyWorld { loom_physics_body($0, d.input) }
    }

    public func isValid(_ body: Int32) -> Bool {
        guard let off = bodyOffset(body) else { return false }
        return (snapBuf[off] & 1) != 0
    }

    public func destroyBody(_ body: Int32) {
        queue(.init(P3WireOp.destroyBody, body))
    }

    public func bodyType(_ body: Int32) -> P3BodyType {
        guard let off = bodyOffset(body) else { return .static }
        return P3BodyType(rawValue: (snapBuf[off] >> 2) & 3) ?? .static
    }

    public func userData(_ body: Int32) -> Int32 {
        guard let off = bodyOffset(body) else { return 0 }
        return p3ReadI32(snapBuf, at: off + 149)
    }

    public func transform(_ body: Int32) -> P3Transform {
        guard let off = bodyOffset(body) else { return P3Transform() }
        return P3Transform(p: p3ReadV3(snapBuf, at: off + 1), q: p3ReadQuat(snapBuf, at: off + 25))
    }

    public func position(_ body: Int32) -> V3 {
        guard let off = bodyOffset(body) else { return .zero }
        return p3ReadV3(snapBuf, at: off + 1)
    }

    public func rotation(_ body: Int32) -> Quat {
        guard let off = bodyOffset(body) else { return p3Identity }
        return p3ReadQuat(snapBuf, at: off + 25)
    }

    public func center(_ body: Int32) -> V3 {
        guard let off = bodyOffset(body) else { return .zero }
        return p3ReadV3(snapBuf, at: off + 81)
    }

    public func mass(_ body: Int32) -> Float {
        guard let off = bodyOffset(body) else { return 0 }
        return p3ReadF32(snapBuf, at: off + 117)
    }

    public func linearVelocity(_ body: Int32) -> V3 {
        guard let off = bodyOffset(body) else { return .zero }
        return p3ReadV3(snapBuf, at: off + 57)
    }

    public func angularVelocity(_ body: Int32) -> V3 {
        guard let off = bodyOffset(body) else { return .zero }
        return p3ReadV3(snapBuf, at: off + 69)
    }

    public func isAwake(_ body: Int32) -> Bool {
        if awakeStale { ensureSnapshot() }
        guard let off = bodyOffset(body) else { return false }
        return (snapBuf[off] & 2) != 0
    }

    public func interpolatedTransform(_ body: Int32, alpha: Float) -> P3Transform {
        guard let off = bodyOffset(body) else { return P3Transform() }
        let a = max(0, min(1, alpha))
        let q = p3ReadQuat(snapBuf, at: off + 25)
        let q0 = p3ReadQuat(snapBuf, at: off + 41)
        let c = p3ReadV3(snapBuf, at: off + 81)
        let c0 = p3ReadV3(snapBuf, at: off + 93)
        let localCenter = p3ReadV3(snapBuf, at: off + 105)
        let qi = simd_slerp(q0, q, a)
        let ci = c0 + (c - c0) * a
        return P3Transform(p: ci - rotate(qi, localCenter), q: qi)
    }

    public func setLinearVelocity(_ body: Int32, _ v: V3) {
        queueBody(P3WireOp.setLinearVelocity, body, v, wakesOthers: true)
    }

    public func setAngularVelocity(_ body: Int32, _ wv: V3) {
        queueBody(P3WireOp.setAngularVelocity, body, wv, wakesOthers: true)
    }

    public func applyLinearImpulse(_ body: Int32, _ impulse: V3, at point: V3? = nil) {
        queueBody(P3WireOp.applyLinearImpulse, body, impulse, point: point)
    }

    public func inverseAngularMass(_ body: Int32, along axis: V3) -> Float {
        guard p3Valid(axis), let off = bodyOffset(body) else { return 0 }
        let bf = snapBuf[off]
        guard (bf & 1) != 0, ((bf >> 2) & 3) == P3BodyType.dynamic.rawValue else { return 0 }
        let m00 = p3ReadF32(snapBuf, at: off + 125)
        let m01 = p3ReadF32(snapBuf, at: off + 129)
        let m02 = p3ReadF32(snapBuf, at: off + 133)
        let m11 = p3ReadF32(snapBuf, at: off + 137)
        let m12 = p3ReadF32(snapBuf, at: off + 141)
        let m22 = p3ReadF32(snapBuf, at: off + 145)
        let angular = V3(m00, m01, m02) * axis.x + V3(m01, m11, m12) * axis.y + V3(m02, m12, m22) * axis.z
        return dot3(axis, angular)
    }

    public func applyAngularImpulse(_ body: Int32, _ impulse: V3) {
        queueBody(P3WireOp.applyAngularImpulse, body, impulse)
    }

    public func applyForce(_ body: Int32, _ force: V3, at point: V3? = nil) {
        queueBody(P3WireOp.applyForce, body, force, point: point)
    }

    public func applyTorque(_ body: Int32, _ torque: V3) {
        queueBody(P3WireOp.applyTorque, body, torque)
    }

    public func setTransform(_ body: Int32, position: V3, rotation: Quat) {
        var edit = LoomPhysics3DEdit(P3WireOp.setTransform, body, position)
        edit.extra = rotation.vector.coordinates
        queue(edit)
    }

    public func wake(_ body: Int32) {
        queueBody(P3WireOp.wake, body)
    }

    public func sleep(_ body: Int32) {
        queueBody(P3WireOp.sleep, body)
    }

    public func setMass(_ body: Int32, mass: Float?, inertia: V3?) {
        var edit = LoomPhysics3DEdit(P3WireOp.setMass, body, inertia ?? .zero)
        edit.extra.0 = mass ?? 0
        edit.hasMass = mass == nil ? 0 : 1
        edit.hasInertia = inertia == nil ? 0 : 1
        queue(edit)
    }

    @discardableResult
    public func addShape(_ body: Int32, _ geometry: P3Geometry, _ d: P3ShapeDef = P3ShapeDef()) -> Int32 {
        var data = P3ShapeInputs()
        let shape = data.shape(geometry, d)
        let id = modifyWorld { loom_physics_shape($0, body, shape, data.values, data.indices) }
        if id >= 0 { heightfieldLinks[id] = nil }
        return id
    }

    @discardableResult
    public func addShapes(_ body: Int32, _ added: [(geometry: P3Geometry, definition: P3ShapeDef)]) -> [Int32] {
        var data = P3ShapeInputs()
        let shapes = added.map { data.shape($0.geometry, $0.definition) }
        let ids = ids(modifyWorld {
            loom_physics_shapes($0, body, shapes, shapes.count, data.values, data.values.count, data.indices, data.indices.count)
        })
        for id in ids where id >= 0 { heightfieldLinks[id] = nil }
        return ids
    }

    package func addHeightfield(_ body: Int32, samples: P3HeightSamples, cell: V3, definition: P3ShapeDef, initialRanges: [SIMD2<Float>]? = nil) -> [Int32] {
        var c = definition.input
        c.size = cell.coordinates
        c.rows = UInt32(max(0, samples.rows))
        c.columns = UInt32(max(0, samples.columns))
        let ranges = initialRanges?.map { LoomPhysics3DHeightRange(low: $0.x, high: $0.y) } ?? []
        let ids = ids(modifyWorld {
            loom_physics_terrain($0, body, c, samples.step, samples.heights, samples.heights.count, ranges, ranges.count)
        })
        let link = P3HeightfieldLink(samples: samples)
        for id in ids { heightfieldLinks[id] = link }
        return ids
    }

    package func refitHeightfield(_ id: Int32) {
        let link = heightfieldLinks[id]
        let samples = link?.samples
        let heights = link?.syncedGeneration == samples?.generation ? [] : samples?.heights ?? []
        let edits = samples?.edits ?? []
        modifyWorld { loom_physics_refit($0, id, heights, heights.count, edits, edits.count, link?.syncedEditCount ?? 0) }
        link?.syncedGeneration = samples?.generation ?? 0
        link?.syncedEditCount = edits.count
    }

    public func shapeUserData(_ shape: Int32) -> Int32 {
        guard let off = shapeOffset(shape) else { return 0 }
        return p3ReadI32(snapBuf, at: off + 5)
    }

    public func shapeBody(_ shape: Int32) -> Int32 {
        guard let off = shapeOffset(shape) else { return -1 }
        return p3ReadI32(snapBuf, at: off + 1)
    }

    public func bodyOwningShape(_ shape: Int32) -> Int32 {
        shapeBody(shape)
    }

    public func isSensor(_ shape: Int32) -> Bool {
        guard let off = shapeOffset(shape) else { return false }
        return (snapBuf[off] & 2) != 0
    }

    @discardableResult
    public func createJoint(_ d: P3JointDef) -> Int32 {
        installJoint { loom_physics_joint($0, d.input) }
    }

    package func installJoint(_ create: (UInt64) -> Int32) -> Int32 {
        totalsStale = true
        awakeStale = true
        flush()
        let id = create(handle)
        if id >= 0 { snapshot.counts.joints += 1 }
        return id
    }

    public func destroyJoint(_ j: Int32) {
        queue(.init(P3WireOp.destroyJoint, j))
    }

    public func setMotorSpeed(_ j: Int32, _ speed: Float) {
        queue(.init(P3WireOp.setMotorSpeed, j, V3(speed, 0, 0)))
    }

    public func hingeAngle(_ j: Int32) -> Float {
        guard let off = jointOffset(j) else { return 0 }
        let kind = (snapBuf[off] >> 1) & 7
        if kind == P3JointType.hinge.rawValue {
            return p3ReadF32(snapBuf, at: off + 5)
        }
        return askNumber(P3WireOp.hingeAngle, j)
    }

    public func jointImpulse(_ id: Int32) -> Float {
        guard let off = jointOffset(id) else { return 0 }
        return p3ReadF32(snapBuf, at: off + 1)
    }

    public func sliderTranslation(_ j: Int32) -> Float {
        guard let off = jointOffset(j) else { return 0 }
        let kind = (snapBuf[off] >> 1) & 7
        if kind == P3JointType.slider.rawValue {
            return p3ReadF32(snapBuf, at: off + 5)
        }
        return askNumber(P3WireOp.sliderTranslation, j)
    }

    public func contactImpulse(_ event: P3ContactEvent) -> Float {
        if !snapDirty && !totalsStale {
            ensureEventsDecoded()
            for i in cachedBeginEvents.indices {
                let e = cachedBeginEvents[i]
                if e.shapeA == event.shapeA && e.shapeB == event.shapeB {
                    return cachedBeginImpulses[i]
                }
            }
        }
        return askNumber(P3WireOp.contactImpulse, event.shapeA, event.shapeB)
    }

    public func visitContactImpulses(_ visit: (Int32, Int32, Float) -> Void) {
        ensureTouchingDecoded()
        let items = cachedTouching
        for item in items {
            guard item.anyAwake && item.impulse > 0 else { continue }
            if snapDirty {
                guard isValid(item.bodyA) && isValid(item.bodyB) else { continue }
            }
            visit(item.bodyA, item.bodyB, item.impulse)
        }
    }

    public func visitTouching(_ body: Int32, _ visit: (Int32, V3, V3, Float) -> Void) {
        ensureTouchingDecoded()
        guard isValid(body) else { return }
        let items = cachedTouching
        for item in items {
            if item.bodyA == body {
                if snapDirty {
                    guard isValid(body) && isValid(item.bodyB) else { continue }
                }
                visit(item.bodyB, -item.normal, item.point, item.impulse)
            } else if item.bodyB == body {
                if snapDirty {
                    guard isValid(body) && isValid(item.bodyA) else { continue }
                }
                visit(item.bodyA, item.normal, item.point, item.impulse)
            }
        }
    }

    public var beginContactEvents: [P3ContactEvent] {
        ensureEventsDecoded()
        return cachedBeginEvents
    }

    public var endContactEvents: [P3ContactEvent] {
        ensureEventsDecoded()
        return cachedEndEvents
    }

    public var sensorBeginEventsList: [P3ContactEvent] {
        ensureEventsDecoded()
        return cachedSensorBeginEvents
    }

    public var sensorEndEventsList: [P3ContactEvent] {
        ensureEventsDecoded()
        return cachedSensorEndEvents
    }

    public func step(_ dt: Float, substeps: Int = 4) {
        guard dt >= 1e-7, dt <= 1, !watchdog.paused else {
            resetEvents()
            return
        }
        refresh(dt, substeps: substeps)
    }

    private func cast(_ query: LoomPhysicsCast) -> P3RayHit? {
        flush()
        let hit = loom_physics_cast(handle, query)
        guard hit.valid else { return nil }
        return P3RayHit(shape: hit.shape, body: hit.body, point: V3(hit.point.0, hit.point.1, hit.point.2),
                        normal: V3(hit.normal.0, hit.normal.1, hit.normal.2), fraction: hit.fraction)
    }

    public func rayCastClosest(from p1: V3, to p2: V3, mask: UInt32 = 0xFFFF_FFFF) -> P3RayHit? {
        cast(.init(nil, P3Transform(p: p1), p2, mask))
    }

    public func overlap(_ shape: P3QueryShape, at xf: P3Transform, mask: UInt32 = 0xFFFF_FFFF, _ results: inout [Int32]) {
        flush()
        results = ids(loom_physics_overlap(handle, .init(shape, xf, .zero, mask)))
    }

    public func shapeCast(_ shape: P3QueryShape, from xf: P3Transform, translation: V3, mask: UInt32 = 0xFFFF_FFFF) -> P3ShapeCastHit? {
        cast(.init(shape, xf, translation, mask))
    }

    package func particleColliders(limit: Int, includeSensors: Bool = false) -> ArraySlice<LoomPhysics3DObstacle> {
        guard limit > 0 else { return [] }
        flush()
        var output = [LoomPhysics3DObstacle](repeating: .init(), count: min(64, limit))
        while true {
            let count = loom_physics_obstacles(handle, limit, includeSensors, &output, output.count)
            if count <= output.count { return output.prefix(count) }
            output = Array(repeating: .init(), count: count)
        }
    }

    func fixture(_ kind: UInt8, count: Int = 0, size: Float, extra: Float = 0, seed: UInt64 = 0) -> [Int32] {
        guard let count = UInt32(exactly: count) else { return [] }
        let answer = modifyWorld { loom_physics_scene($0, kind, count, size, extra, seed) }
        return ids(answer)
    }

    private func ids(_ answer: LoomBridgeAnswer) -> [Int32] {
        guard let result = try? LoomBridgeObject(answer), answer.length > 0 else { return [] }
        var ids = [Int32](repeating: 0, count: answer.length)
        return result.use { loom_physics_scene_ids($0, &ids, ids.count) } ? ids : []
    }

}

private extension LoomPhysicsTable {
    @inline(__always) func offset(_ id: Int32) -> Int? {
        guard id >= 0, Int(id) < count else { return nil }
        return start + Int(id) * stride
    }
}
