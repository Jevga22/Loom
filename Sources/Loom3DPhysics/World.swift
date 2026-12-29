import CLoomBridge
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

    var pending = P3WireWriter(capacity: 512)
    var pendingCount: UInt32 = 0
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
            let v = newValue.validated
            _def = v
            queueVoid { w in
                w.u8(P3WireOp.setDef)
                w.worldDef(v)
            }
        }
    }

    public var profiling: Bool {
        get { _profiling }
        set {
            _profiling = newValue
            queueVoid { w in
                w.u8(P3WireOp.setProfiling)
                w.bool(newValue)
            }
        }
    }

    public init(_ def: P3WorldDef = P3WorldDef()) {
        let validated = def.validated
        self._def = validated
        var w = P3WireWriter(capacity: 128)
        w.worldDef(validated)
        self.handle = P3FFI.worldCreate(w.bytes)
        pending.resetForBatch()
        queueVoid { w in
            w.u8(P3WireOp.setWatchdog)
            w.bool(false)
            w.bool(false)
            w.bool(false)
        }
    }

    deinit {
        if handle != 0 {
            P3FFI.worldDestroy(handle)
        }
    }

    @inline(__always) func queueVoid(_ encode: (inout P3WireWriter) -> Void) {
        encode(&pending)
        pendingCount &+= 1
        snapDirty = true
    }

    private func queueBody(_ command: UInt8, _ body: Int32, _ vector: V3? = nil, wakesOthers: Bool = false, _ encode: (inout P3WireWriter) -> Void = { _ in }) {
        pending.u8(command)
        pending.i32(body)
        if let vector { pending.v3(vector) }
        encode(&pending)
        pendingCount &+= 1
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

    private func send(_ out: inout [UInt8]) -> Int {
        pending.patchBatchCount(pendingCount)
        let len = P3FFI.worldExec(handle, input: pending.bytes, out: &out)
        pending.resetForBatch()
        pendingCount = 0
        return len
    }

    package func modifyWorld(_ update: (UInt64) -> Void) {
        if pendingCount > 0 { _ = send(&scratchOut) }
        snapDirty = true
        update(handle)
    }

    func execScratch(_ encode: (inout P3WireWriter) -> Void) -> Int {
        encode(&pending)
        pendingCount &+= 1
        return send(&scratchOut)
    }

    private func createdId(_ len: Int) -> Int32 {
        guard len >= 8 else { return -1 }
        var r = P3WireReader(scratchOut, start: 4, end: len)
        let id = r.i32()
        if let err = r.optionalString() { snapLastAdmissionError = err }
        return id
    }

    private func askNumber(_ question: UInt8, _ id: Int32, _ other: Int32? = nil) -> Float {
        let len = execScratch { w in
            w.u8(question)
            w.i32(id)
            if let other { w.i32(other) }
        }
        guard len >= 8 else { return 0 }
        var r = P3WireReader(scratchOut, start: 4, end: len)
        return r.f32()
    }

    private func execSnap(_ encode: (inout P3WireWriter) -> Void) -> Int {
        encode(&pending)
        pendingCount &+= 1
        snapLen = send(&snapBuf)
        return snapLen
    }

    private func ensureSnapshot() {
        guard snapDirty || totalsStale else { return }
        let len = execSnap { w in
            w.u8(P3WireOp.getSnapshot)
            w.u32(P3WireOp.snapAll)
        }
        parseSnapshotHeader(len: len)
    }

    private func readSnapshot(_ bytes: [UInt8], length: Int) -> LoomPhysicsSnapshot {
        let result = loom_physics_snapshot(bytes, length)
        if result.message > 0 {
            var reader = P3WireReader(bytes, start: result.message, end: length)
            snapLastAdmissionError = reader.optionalString()
        } else {
            snapLastAdmissionError = nil
        }
        return result
    }

    private func parseSnapshotHeader(len: Int) {
        snapDirty = false
        totalsStale = false
        awakeStale = false
        snapshotCount += 1
        eventsDecoded = false
        touchingDecoded = false
        snapshot = readSnapshot(snapBuf, length: len)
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
        let len = execScratch { w in
            w.u8(P3WireOp.memoryReport)
        }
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
        snapDirty = true
        let len = execScratch { w in
            w.u8(P3WireOp.createBody)
            w.bodyDef(d)
        }
        return createdId(len)
    }

    public func isValid(_ body: Int32) -> Bool {
        guard let off = bodyOffset(body) else { return false }
        return (snapBuf[off] & 1) != 0
    }

    public func destroyBody(_ body: Int32) {
        queueVoid { w in
            w.u8(P3WireOp.destroyBody)
            w.i32(body)
        }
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
        queueBody(P3WireOp.applyLinearImpulse, body, impulse) { w in
            w.bool(point != nil)
            if let point { w.v3(point) }
        }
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
        queueBody(P3WireOp.applyForce, body, force) { w in
            w.bool(point != nil)
            if let point { w.v3(point) }
        }
    }

    public func applyTorque(_ body: Int32, _ torque: V3) {
        queueBody(P3WireOp.applyTorque, body, torque)
    }

    public func setTransform(_ body: Int32, position: V3, rotation: Quat) {
        queueVoid { w in
            w.u8(P3WireOp.setTransform)
            w.i32(body)
            w.v3(position)
            w.quat(rotation)
        }
    }

    public func wake(_ body: Int32) {
        queueBody(P3WireOp.wake, body)
    }

    public func sleep(_ body: Int32) {
        queueBody(P3WireOp.sleep, body)
    }

    public func setMass(_ body: Int32, mass: Float?, inertia: V3?) {
        queueVoid { w in
            w.u8(P3WireOp.setMass)
            w.i32(body)
            var flags: UInt8 = 0
            if mass != nil { flags |= 1 }
            if inertia != nil { flags |= 2 }
            w.u8(flags)
            if let m = mass { w.f32(m) }
            if let i = inertia { w.v3(i) }
        }
    }

    @discardableResult
    public func addShape(_ body: Int32, _ geometry: P3Geometry, _ d: P3ShapeDef = P3ShapeDef()) -> Int32 {
        snapDirty = true
        let len = execScratch { w in
            w.u8(P3WireOp.addShape)
            w.i32(body)
            w.geometry(geometry)
            w.shapeDef(d)
        }
        let id = createdId(len)
        if id >= 0 { heightfieldLinks[id] = nil }
        return id
    }

    @discardableResult
    public func addShapes(_ body: Int32, _ added: [(geometry: P3Geometry, definition: P3ShapeDef)]) -> [Int32] {
        snapDirty = true
        let len = execScratch { w in
            w.u8(P3WireOp.addShapes)
            w.i32(body)
            w.u32(UInt32(added.count))
            for item in added {
                w.geometry(item.geometry)
                w.shapeDef(item.definition)
            }
        }
        let ids = readI32Array(len: len, admission: true)
        for id in ids where id >= 0 { heightfieldLinks[id] = nil }
        return ids
    }

    package func addHeightfield(_ body: Int32, samples: P3HeightSamples, cell: V3, definition: P3ShapeDef, initialRanges: [SIMD2<Float>]? = nil) -> [Int32] {
        snapDirty = true
        let len = execScratch { w in
            w.u8(P3WireOp.addHeightfieldPrepared)
            w.i32(body)
            w.u32(UInt32(max(0, samples.columns)))
            w.u32(UInt32(max(0, samples.rows)))
            w.f32(samples.step)
            w.u32(UInt32(samples.heights.count))
            for h in samples.heights { w.f32(h) }
            w.v3(cell)
            w.shapeDef(definition)
            if let ranges = initialRanges, !ranges.isEmpty {
                w.u32(UInt32(ranges.count))
                for rg in ranges {
                    w.f32(rg.x)
                    w.f32(rg.y)
                }
            } else {
                w.u32(0)
            }
        }
        let ids = readI32Array(len: len, admission: true)
        if !ids.isEmpty {
            let link = P3HeightfieldLink(samples: samples)
            for id in ids { heightfieldLinks[id] = link }
        }
        return ids
    }

    package func refitHeightfield(_ id: Int32) {
        let link = heightfieldLinks[id]
        queueVoid { w in
            w.u8(P3WireOp.refitHeightfield)
            w.u32(1)
            w.i32(id)
            if let link {
                let s = link.samples
                if link.syncedGeneration != s.generation {
                    w.u8(2)
                    w.u32(UInt32(s.heights.count))
                    for h in s.heights { w.f32(h) }
                    link.syncedGeneration = s.generation
                    link.syncedEditCount = s.edits.count
                } else if link.syncedEditCount < s.edits.count {
                    let start = link.syncedEditCount
                    let count = s.edits.count - start
                    w.u8(1)
                    w.u32(UInt32(count))
                    for i in start..<s.edits.count {
                        w.u32(UInt32(s.edits[i].index))
                        w.f32(s.edits[i].height)
                    }
                    link.syncedEditCount = s.edits.count
                } else {
                    w.u8(0)
                }
            } else {
                w.u8(0)
            }
        }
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
        totalsStale = true
        awakeStale = true
        let len = execScratch { w in
            w.u8(P3WireOp.createJoint)
            w.jointDef(d)
        }
        let id = createdId(len)
        if id >= 0 { snapshot.counts.joints += 1 }
        return id
    }

    public func destroyJoint(_ j: Int32) {
        queueVoid { w in
            w.u8(P3WireOp.destroyJoint)
            w.i32(j)
        }
    }

    public func setMotorSpeed(_ j: Int32, _ speed: Float) {
        queueVoid { w in
            w.u8(P3WireOp.setMotorSpeed)
            w.i32(j)
            w.f32(speed)
        }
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
        let start = watchdog.enabled ? DispatchTime.now().uptimeNanoseconds : 0
        let clampedSubsteps = UInt32(max(1, min(substeps, 16)))
        if snapshot.counts.sleeping != 0 && !snapDirty && !totalsStale && pendingCount == 0 {
            let len = execScratch { w in
                w.u8(P3WireOp.step)
                w.f32(dt)
                w.u32(clampedSubsteps)
                w.u32(0)
            }
            if len >= 4 {
                snapshot.counts = readSnapshot(scratchOut, length: len).counts
                resetEvents()
                if snapshot.counts.sleeping == 0 { snapDirty = true }
            }
        } else {
            let len = execSnap { w in
                w.u8(P3WireOp.step)
                w.f32(dt)
                w.u32(clampedSubsteps)
                w.u32(P3WireOp.snapAll)
            }
            parseSnapshotHeader(len: len)
        }
        if watchdog.enabled {
            let ms = Double(DispatchTime.now().uptimeNanoseconds - start) / 1e6
            watchdog.record(ms, budget: _def.limits.stepBudgetMs, steps: _def.limits.watchdogSteps)
        }
    }

    private func cast(_ encode: (inout P3WireWriter) -> Void) -> P3RayHit? {
        let len = execScratch(encode)
        guard len >= 5 else { return nil }
        var r = P3WireReader(scratchOut, start: 4, end: len)
        guard r.bool() else { return nil }
        return P3RayHit(shape: r.i32(), body: r.i32(), point: r.v3(), normal: r.v3(), fraction: r.f32())
    }

    public func rayCastClosest(from p1: V3, to p2: V3, mask: UInt32 = 0xFFFF_FFFF) -> P3RayHit? {
        cast { w in
            w.u8(P3WireOp.rayCastClosest)
            w.v3(p1)
            w.v3(p2)
            w.u32(mask)
        }
    }

    public func overlap(_ shape: P3QueryShape, at xf: P3Transform, mask: UInt32 = 0xFFFF_FFFF, _ results: inout [Int32]) {
        results.removeAll(keepingCapacity: true)
        let len = execScratch { w in
            w.u8(P3WireOp.overlap)
            w.queryShape(shape)
            w.transform(xf)
            w.u32(mask)
        }
        guard len >= 8 else { return }
        var r = P3WireReader(scratchOut, start: 4, end: len)
        let n = Int(r.u32())
        for _ in 0..<n { results.append(r.i32()) }
    }

    public func shapeCast(_ shape: P3QueryShape, from xf: P3Transform, translation: V3, mask: UInt32 = 0xFFFF_FFFF) -> P3ShapeCastHit? {
        cast { w in
            w.u8(P3WireOp.shapeCast)
            w.queryShape(shape)
            w.transform(xf)
            w.v3(translation)
            w.u32(mask)
            w.u8(0)
            w.i32(-1)
        }
    }

    public func particleColliders(limit: Int, includeSensors: Bool = false)
        -> [(pose: P3Transform, half: V3, radius: Float, category: UInt32, mask: UInt32, sensor: Bool, body: Int32)] {
        guard limit > 0 else { return [] }
        let len = execScratch { w in
            w.u8(P3WireOp.particleColliders)
            w.u32(UInt32(limit))
            w.bool(includeSensors)
        }
        guard len >= 8 else { return [] }
        var r = P3WireReader(scratchOut, start: 4, end: len)
        let n = Int(r.u32())
        var out: [(pose: P3Transform, half: V3, radius: Float, category: UInt32, mask: UInt32, sensor: Bool, body: Int32)] = []
        out.reserveCapacity(n)
        for _ in 0..<n {
            out.append((r.transform(), r.v3(), r.f32(), r.u32(), r.u32(), r.bool(), r.i32()))
        }
        return out
    }

    func sceneGround(_ halfSize: Float) -> Int32 {
        snapDirty = true
        let len = execScratch { w in
            w.u8(P3WireOp.sceneGround)
            w.f32(halfSize)
        }
        guard len >= 8 else { return -1 }
        var r = P3WireReader(scratchOut, start: 4, end: len)
        return r.i32()
    }

    private func pile(_ kind: UInt8, _ count: Int, _ half: Float, x: Float? = nil) -> [Int32] {
        snapDirty = true
        let len = execScratch { w in
            w.u8(kind)
            w.u32(UInt32(count))
            w.f32(half)
            if let x { w.f32(x) }
        }
        return readI32Array(len: len)
    }

    func sceneTower(height: Int, half: Float, x: Float) -> [Int32] {
        pile(P3WireOp.sceneTower, height, half, x: x)
    }

    func scenePyramid(rows: Int, half: Float) -> [Int32] {
        pile(P3WireOp.scenePyramid, rows, half)
    }

    func sceneSquarePyramid(levels: Int, half: Float) -> [Int32] {
        pile(P3WireOp.sceneSquarePyramid, levels, half)
    }

    func sceneHeightfieldGround(cells: Int, size: Float) -> Int32 {
        snapDirty = true
        let len = execScratch { w in
            w.u8(P3WireOp.sceneHeightfieldGround)
            w.u32(UInt32(cells))
            w.f32(size)
        }
        guard len >= 8 else { return -1 }
        var r = P3WireReader(scratchOut, start: 4, end: len)
        return r.i32()
    }

    func sceneWalls(half: Float, height: Float) {
        queueVoid { w in
            w.u8(P3WireOp.sceneWalls)
            w.f32(half)
            w.f32(height)
        }
    }

    func sceneMixed(count: Int, seed: UInt64, area: Float) -> [Int32] {
        snapDirty = true
        let len = execScratch { w in
            w.u8(P3WireOp.sceneMixed)
            w.u32(UInt32(count))
            w.u64(seed)
            w.f32(area)
        }
        return readI32Array(len: len)
    }

    private func readI32Array(len: Int, admission: Bool = false) -> [Int32] {
        guard len >= 8 else { return [] }
        var r = P3WireReader(scratchOut, start: 4, end: len)
        let n = Int(r.u32())
        var out: [Int32] = []
        out.reserveCapacity(n)
        for _ in 0..<n { out.append(r.i32()) }
        if admission, let error = r.optionalString() { snapLastAdmissionError = error }
        return out
    }
}

private extension LoomPhysicsTable {
    @inline(__always) func offset(_ id: Int32) -> Int? {
        guard id >= 0, Int(id) < count else { return nil }
        return start + Int(id) * stride
    }
}
