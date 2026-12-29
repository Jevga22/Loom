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

public final class P3World {
    package let handle: UInt64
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
    private var eventsDecoded = true
    private var touchingDecoded = true
    private var cachedBeginEvents: [P3ContactEvent] = []
    private var cachedEndEvents: [P3ContactEvent] = []
    private var cachedSensorBeginEvents: [P3ContactEvent] = []
    private var cachedSensorEndEvents: [P3ContactEvent] = []
    private var cachedTouching: [P3ContactEvent] = []

    private var heightfieldLinks: [Int32: P3HeightfieldLink] = [:]

    public var def: P3WorldDef {
        didSet {
            def = def.validated
            modifyWorld { loom_physics_configure($0, def) }
        }
    }

    public var profiling = false {
        didSet { queue(.init(P3WireOp.setProfiling, profiling ? 1 : 0)) }
    }

    public init(_ def: P3WorldDef = P3WorldDef()) {
        self.def = def.validated
        handle = loom_physics_start(self.def)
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
        return len >= 8 ? p3ReadF32(scratchOut, at: 4) : 0
    }

    private func ensureSnapshot() {
        if snapDirty || totalsStale { refresh() }
    }

    private func refresh(_ dt: Float? = nil, substeps: Int = 0) {
        let sleeping = dt != nil && snapshot.counts.sleeping != 0 && !snapDirty && !totalsStale && pending.isEmpty
        let request = LoomPhysicsFrameRequest(elapsed: dt ?? 0, substeps: substeps,
            measurement: dt != nil && watchdog.enabled ? watchdog.clock?() ?? .nan : .nan,
            budget: def.limits.stepBudgetMs, limit: def.limits.watchdogSteps, over: watchdog.overBudget,
            enabled: watchdog.enabled, sleeping: sleeping, tick: dt != nil)
        func read(_ output: inout [UInt8]) -> LoomPhysicsFrameResult {
            let result = loom_physics_refresh(handle, pending, pending.count, request, &output, output.count)
            guard result.length > 0, P3FFI.finish(handle, result.length, &output) == result.length else { return .init() }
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
        cachedEndEvents.removeAll(keepingCapacity: true)
        cachedSensorBeginEvents.removeAll(keepingCapacity: true)
        cachedSensorEndEvents.removeAll(keepingCapacity: true)
        eventsDecoded = true
    }

    private func readContacts(_ table: LoomPhysics3DEvents, kind: UInt8, into result: inout [P3ContactEvent]) {
        let count = Int(table.count)
        if result.count > count { result.removeLast(result.count - count) }
        guard count > 0 else { return }
        if result.count < count { result.append(contentsOf: repeatElement(.init(), count: count - result.count)) }
        if !loom_physics_contacts(snapBuf, snapLen, table, kind, &result, count) { result.removeAll() }
    }

    @inline(__always) private func events(_ read: () -> [P3ContactEvent]) -> [P3ContactEvent] {
        ensureSnapshot()
        if eventsDecoded { return read() }
        readContacts(snapshot.begin, kind: 0, into: &cachedBeginEvents)
        readContacts(snapshot.end, kind: 1, into: &cachedEndEvents)
        readContacts(snapshot.sensorBegin, kind: 2, into: &cachedSensorBeginEvents)
        readContacts(snapshot.sensorEnd, kind: 2, into: &cachedSensorEndEvents)
        eventsDecoded = true
        return read()
    }

    private func ensureTouchingDecoded() {
        ensureSnapshot()
        guard !touchingDecoded else { return }
        readContacts(snapshot.touching, kind: 3, into: &cachedTouching)
        touchingDecoded = true
    }

    @inline(__always) private func bodyOffset(_ body: Int32) -> Int? {
        if snapDirty || isStale(body) { ensureSnapshot() }
        return snapshot.bodies.offset(body)
    }

    private var totals: LoomPhysicsCounts {
        ensureSnapshot()
        return snapshot.counts
    }

    public var stepCount: Int { totals.steps }
    public var awakeBodyCount: Int { totals.awake }
    public var bodyCount: Int { totals.bodies }
    public var contactCount: Int { totals.contacts }
    public var isSleeping: Bool { totals.sleeping != 0 }

    public var jointCount: Int {
        if snapDirty { ensureSnapshot() }
        return snapshot.counts.joints
    }

    @discardableResult
    public func createBody(_ d: P3BodyDef) -> Int32 {
        modifyWorld { loom_physics_body($0, d) }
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

    public func transform(_ body: Int32) -> P3Transform {
        guard let off = bodyOffset(body) else { return P3Transform() }
        return P3Transform(p: p3ReadV3(snapBuf, at: off + 1), q: p3ReadQuat(snapBuf, at: off + 25))
    }

    @inline(__always) private func bodyVector(_ body: Int32, at field: Int) -> V3 {
        guard let off = bodyOffset(body) else { return .zero }
        return p3ReadV3(snapBuf, at: off + field)
    }

    public func position(_ body: Int32) -> V3 { bodyVector(body, at: 1) }
    public func center(_ body: Int32) -> V3 { bodyVector(body, at: 81) }
    public func linearVelocity(_ body: Int32) -> V3 { bodyVector(body, at: 57) }
    public func angularVelocity(_ body: Int32) -> V3 { bodyVector(body, at: 69) }

    public func rotation(_ body: Int32) -> Quat {
        guard let off = bodyOffset(body) else { return p3Identity }
        return p3ReadQuat(snapBuf, at: off + 25)
    }

    public func mass(_ body: Int32) -> Float {
        guard let off = bodyOffset(body) else { return 0 }
        return p3ReadF32(snapBuf, at: off + 117)
    }

    public func isAwake(_ body: Int32) -> Bool {
        if awakeStale { ensureSnapshot() }
        guard let off = bodyOffset(body) else { return false }
        return (snapBuf[off] & 2) != 0
    }

    public func interpolatedTransform(_ body: Int32, alpha: Float) -> P3Transform {
        if snapDirty || isStale(body) { ensureSnapshot() }
        let pose = loom_physics_interpolate(snapBuf, snapLen, snapshot.bodies, body, alpha)
        return P3Transform(p: V3(pose.x, pose.y, pose.z), q: Quat(ix: pose.i, iy: pose.j, iz: pose.k, r: pose.w))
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

    @discardableResult
    public func addShape(_ body: Int32, _ geometry: P3QueryShape, _ d: P3ShapeDef = P3ShapeDef()) -> Int32 {
        var shape = d
        switch geometry {
        case let .sphere(r): shape.size = (r, 0, 0)
        case let .box(h): (shape.kind, shape.size) = (1, h.coordinates)
        }
        let id = modifyWorld { loom_physics_shape($0, body, shape, nil, nil) }
        if id >= 0 { heightfieldLinks[id] = nil }
        return id
    }

    package func addHeightfield(_ body: Int32, samples: P3HeightSamples, cell: V3, definition: P3ShapeDef, initialRanges: [SIMD2<Float>]? = nil) -> [Int32] {
        var c = definition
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

    @inline(__always) private func frameOffset(_ id: Int32, joint: Bool) -> Int? {
        ensureSnapshot()
        let range = joint ? snapshot.joints : snapshot.shapes
        guard UInt32(bitPattern: id) < range.count else { return nil }
        let offset = Int(range.start) + Int(id) * 9
        return snapBuf[offset] & 1 == 0 ? nil : offset
    }

    public func bodyOwningShape(_ shape: Int32) -> Int32 {
        guard let offset = frameOffset(shape, joint: false) else { return -1 }
        return Int32(bitPattern: p3ReadU32(snapBuf, at: offset + 1))
    }

    public func isSensor(_ shape: Int32) -> Bool {
        guard let offset = frameOffset(shape, joint: false) else { return false }
        return snapBuf[offset] & 2 != 0
    }

    @discardableResult
    public func createJoint(_ d: P3JointDef) -> Int32 {
        installJoint { loom_physics_joint($0, d) }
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
        guard let offset = frameOffset(j, joint: true) else { return 0 }
        guard (snapBuf[offset] >> 1) & 7 == P3JointType.hinge.rawValue else { return askNumber(P3WireOp.hingeAngle, j) }
        return p3ReadF32(snapBuf, at: offset + 5)
    }

    public func jointImpulse(_ id: Int32) -> Float {
        guard let offset = frameOffset(id, joint: true) else { return 0 }
        return p3ReadF32(snapBuf, at: offset + 1)
    }

    public func contactImpulse(_ event: P3ContactEvent) -> Float {
        if !snapDirty && !totalsStale {
            if let hit = beginContactEvents.first(where: { $0.shapeA == event.shapeA && $0.shapeB == event.shapeB }) {
                return hit.impulse
            }
        }
        return askNumber(P3WireOp.contactImpulse, event.shapeA, event.shapeB)
    }

    public func visitContactImpulses(_ visit: (Int32, Int32, Float) -> Void) {
        ensureTouchingDecoded()
        for item in cachedTouching {
            guard item.awake != 0 && item.impulse > 0 else { continue }
            if snapDirty {
                guard isValid(item.bodyA) && isValid(item.bodyB) else { continue }
            }
            visit(item.bodyA, item.bodyB, item.impulse)
        }
    }

    public func visitTouching(_ body: Int32, _ visit: (Int32, V3, V3, Float) -> Void) {
        ensureTouchingDecoded()
        guard isValid(body) else { return }
        for item in cachedTouching where item.bodyA == body || item.bodyB == body {
            let first = item.bodyA == body
            let other = first ? item.bodyB : item.bodyA
            if snapDirty && !(isValid(body) && isValid(other)) { continue }
            visit(other, first ? -item.normal : item.normal, item.point, item.impulse)
        }
    }

    public var beginContactEvents: [P3ContactEvent] { events { cachedBeginEvents } }
    public var endContactEvents: [P3ContactEvent] { events { cachedEndEvents } }
    public var sensorBeginEventsList: [P3ContactEvent] { events { cachedSensorBeginEvents } }
    public var sensorEndEventsList: [P3ContactEvent] { events { cachedSensorEndEvents } }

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

    public func shapeCast(_ shape: P3QueryShape, from xf: P3Transform, translation: V3, mask: UInt32 = 0xFFFF_FFFF) -> P3RayHit? {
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

    func fixture(_ kind: UInt8, count: Int = 0, size: Float, seed: UInt64 = 0) -> [Int32] {
        guard let count = UInt32(exactly: count) else { return [] }
        let answer = modifyWorld { loom_physics_scene($0, kind, count, size, 0, seed) }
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
