import CLoomBridge
import Foundation
import LoomSIMD
import LoomCore
import Loom3DPhysics
import LoomDeformables
import LoomGame

public struct ScenePhysicsStats {
    public var bodies = 0
    public var awake = 0
    public var joints = 0
    public var steps = 0
    public var lastStepMs: Double = 0
    public var paused = false
}

final class ScenePhysics {
    struct ContactNote {
        var a: Node3D?
        var b: Node3D?
        var speed: Float
    }

    static let hz: Double = 60
    static let substeps = 4
    static let maxStepsPerFrame = 4
    static let maxEventsPerFrame = 16

    let world: P3World
    let limits: P3Limits
    var owners: ContiguousArray<Node3D?> = []
    var live: [Node3D] = []
    var ground: Int32 = -1
    var clock = LoomFixedClock(hz: Int(ScenePhysics.hz), maxSteps: ScenePhysics.maxStepsPerFrame)
    var tickEvery = Int.max
    var fixedTick: (() -> Void)?
    private var tickTime: Double?
    var fixedTime: Double { tickTime ?? clock.time }
    var layerNames: [String] = []
    var navAgents: [Int32: P3NavAgent] = [:]
    var generation = 0
    var followers = 0
    var staticTweens = 0
    var wantsContacts = false
    var wantsSensors = false
    var contacts: [ContactNote] = []
    private var eventIds: [(String, String, String, Value)] = []
    var sensors: [(Node3D?, Node3D?)] = []
    var stats = ScenePhysicsStats()
    var handlers: Set<String>
    var fields: [LoomPhysicsField] = []
    var seed: UInt64 = 1
    var deformables: [P3Deformable] = []
    var deformableTime: Double = 0
    var extended: [Int32: P3ExtendedBody] = [:]
    var hasBreakableBodies = false
    var notes: [(String, [Value])] = []
    var grabbed: P3Grab?
    static let maxCharacters = 16
    var characters: Set<Int32> = []
    var vehicles: [Int32: P3Vehicle] = [:]
    var wheelNodes: [Node3D] = []

    init(trust: LoomTrust, gravity: F3, handlers: Set<String>) {
        self.handlers = handlers
        var def = P3WorldDef(gravity: gravity)
        switch trust {
        case .untrusted:
            limits = .untrusted
            def.workers = 1
        case .user:
            limits = .user
            def.workers = 2
        case .app:
            limits = .app
        }
        def.limits = limits
        world = P3World(def)
        wantsContacts = handlers.contains("collide3d")
        wantsSensors = handlers.contains("sensor3d")
        contacts.reserveCapacity(ScenePhysics.maxEventsPerFrame)
        sensors.reserveCapacity(ScenePhysics.maxEventsPerFrame)
    }

    var kicked = false
    var sleeping: Bool { (!kicked && world.isSleeping && !deformablesAwake && grabbed == nil) || world.watchdog.paused }

    func setGravity(_ g: F3) {
        guard world.def.gravity != g else { return }
        world.def.gravity = g
        wakeAll()
        kicked = true
    }

    func resume() {
        guard world.watchdog.paused else { return }
        world.watchdog.resume()
        kicked = true
    }

    func wakeAll() {
        for n in live where n.body >= 0 { world.wake(n.body) }
        for model in deformables { wakeDeformable(model) }
        kicked = true
    }

    func owner(_ body: Int32) -> Node3D? {
        body >= 0 && Int(body) < owners.count ? owners[Int(body)] : nil
    }

    // MARK: sync

    func sync(_ scene: Scene3DModel) {
        generation &+= 1
        let gen = generation
        var created = false
        for n in scene.authoredNodes {
            guard n.bodySpec != .null, n.terrain.map({ !$0.chunks.isEmpty && $0.grid.samples != nil }) ?? true else {
                if n.body >= 0 { destroy(n) }
                continue
            }
            n.seen = gen
            if n.bodyDirty {
                if n.physicsBroken { n.driven = false; n.physicsBroken = false }
                n.brokenJoints.removeAll()
                if n.deformedMesh != nil {
                    removeDeformable(n)
                    scene.batchesDirty = true
                    scene.update()
                }
            }
            if n.physicsBroken { continue }
            if n.kind == .mesh, let spec = n.bodySpec.asRecord, let type = spec["type"]?.asString,
               let kind = ParticleKind(rawValue: type), kind != .fluid && kind != .particles {
                if n.body >= 0 { destroy(n) }
                if n.visible, n.deformedMesh == nil, createDeformable(n, kind: kind, spec: spec) {
                    created = true
                    scene.batchesDirty = true
                }
                n.bodyDirty = false
                n.poseDirty = false
                continue
            }
            if let terrain = n.terrain, n.body >= 0 {
                let scale = Self.worldScale(n.world) * n.size
                n.bodyDirty = n.bodyDirty || scale != terrain.colliderScale
                let pose = docPose(n)
                n.poseDirty = n.poseDirty || pose.p != n.bodyPos || pose.q.vector != n.bodyRot.vector
            }
            if n.body >= 0 && n.bodyDirty {
                destroy(n)
            }
            if n.body < 0 {
                if create(n, scene) { created = true }
                n.bodyDirty = false
                n.poseDirty = n.body >= 0 && n.bodyType == .static && n.tweenStart >= 0
                continue
            }
            n.bodyDirty = false
            if n.poseDirty {
                n.poseDirty = n.bodyType == .static && n.tweenStart >= 0
                if n.bodyType == .static {
                    place(n, docPose(n))
                    for model in deformables { wakeDeformable(model) }
                }
                if n.follows { kicked = true }
            }
        }
        var i = 0
        while i < live.count {
            let n = live[i]
            if n.seen != gen || n.bodySpec == .null || n.element == nil {
                destroy(n)
                continue
            }
            i += 1
        }
        for model in deformables where model.node.seen != gen || model.node.element == nil || !model.node.visible {
            removeDeformable(model.node)
            scene.batchesDirty = true
        }
        if created { kicked = true }
        if created || live.contains(where: { $0.jointsPending }) { buildJoints(scene) }
        attachWheels(scene)
        followers = live.reduce(0) { $0 + ($1.follows ? 1 : 0) }
        staticTweens = live.reduce(0) { $0 + ($1.poseDirty ? 1 : 0) }
        stats.bodies = world.bodyCount + deformables.count
        stats.joints = world.jointCount
    }

    func docPose(_ n: Node3D) -> P3Transform {
        let m = n.world
        let c0 = F3(m.columns.0.x, m.columns.0.y, m.columns.0.z), c1 = F3(m.columns.1.x, m.columns.1.y, m.columns.1.z), c2 = F3(m.columns.2.x, m.columns.2.y, m.columns.2.z)
        let l0 = simd_length(c0), l1 = simd_length(c1), l2 = simd_length(c2)
        let p = F3(m.columns.3.x, m.columns.3.y, m.columns.3.z)
        guard l0 > 1e-6, l1 > 1e-6, l2 > 1e-6 else { return P3Transform(p: p) }
        let r = simd_float3x3(c0 / l0, c1 / l1, c2 / l2)
        var q = simd_quatf(r)
        if !(q.vector.x.isFinite && q.vector.y.isFinite && q.vector.z.isFinite && q.vector.w.isFinite) || simd_length(q.vector) < 1e-6 { q = simd_quatf(ix: 0, iy: 0, iz: 0, r: 1) }
        return P3Transform(p: p, q: simd_normalize(q))
    }

    static func worldScale(_ m: M4) -> F3 {
        F3(simd_length(F3(m.columns.0.x, m.columns.0.y, m.columns.0.z)), simd_length(F3(m.columns.1.x, m.columns.1.y, m.columns.1.z)), simd_length(F3(m.columns.2.x, m.columns.2.y, m.columns.2.z)))
    }

    static func float(_ r: LoomRecord, _ key: String, _ fallback: Float, _ range: ClosedRange<Float>) -> Float {
        guard let d = r[key]?.asDouble, d.isFinite else { return fallback }
        return max(range.lowerBound, min(range.upperBound, Float(d)))
    }

    static func vec(_ r: LoomRecord, _ key: String, limit: Float) -> F3? {
        guard let l = r[key]?.asList, l.count == 3 else { return nil }
        var out = F3(0, 0, 0)
        for i in 0..<3 {
            guard let d = l[i].asDouble, d.isFinite else { return nil }
            out[i] = max(-limit, min(limit, Float(d)))
        }
        return out
    }

    private func pieces(_ node: Node3D, in scene: Scene3DModel, hull: Bool, setup: LoomBodySetup3D) -> ([LoomBodyPiece3D], [Vertex3D]) {
        var pieces = [LoomBodyPiece3D]()
        var meshes = [MeshEntry]()
        func add(_ child: Node3D) {
            guard let mesh = child.mesh else { return }
            let form = child.kind == .mesh ? child.spec.asRecord?["shape"]?.asString : nil
            pieces.append(.init(world: .init(child.world), size: .init(child.size), lo: .init(mesh.lo), hi: .init(mesh.hi),
                                kind: form == "sphere" ? 1 : form == "cylinder" ? 2 : 0))
            if hull { meshes.append(mesh) }
        }
        if node.kind == .group, let index = scene.nodes.firstIndex(where: { $0 === node }) {
            var inside = Set([index])
            for i in (index + 1)..<scene.nodes.count {
                let child = scene.nodes[i]
                guard inside.contains(child.parent) else { break }
                inside.insert(i)
                if child.bodySpec == .null && scene.nodes[child.parent].kind != .terrain { add(child) }
            }
        } else if node.terrain == nil {
            add(node)
        }
        guard !meshes.isEmpty else { return (pieces, []) }
        let first = meshes.count == 1 ? 0 : loom_scene_hull_piece(setup, pieces, pieces.count)
        return (pieces, meshes.indices.contains(first) ? meshes[first].data?.vertices ?? [] : [])
    }

    @discardableResult
    func create(_ n: Node3D, _ scene: Scene3DModel) -> Bool {
        guard case let .record(r) = n.bodySpec else { return false }
        let kind = n.terrain == nil ? r["type"]?.asString : "static"
        if kind == "wheel" {
            if !wheelNodes.contains(where: { $0 === n }) && wheelNodes.count < ScenePhysics.maxVehicles * ScenePhysics.maxWheels { wheelNodes.append(n) }
            return false
        }
        let vehicle = kind == "vehicle" && vehicles.count < ScenePhysics.maxVehicles
        let character = kind == "character" && characters.count < ScenePhysics.maxCharacters
        let pose = docPose(n)
        let layer = layerBits(r["layer"])
        let setup = LoomBodySetup3D(inverse: .init(M3D.tqs(pose.p, pose.q, F3(repeating: 1)).inverse),
            position: .init(pose.p), rotation: .init(pose.q.vector),
            category: layer ?? LoomPhysicsMaterial.bits(r["category"], default: 1),
            mask: layerBits(r["collidesWith"]) ?? LoomPhysicsMaterial.bits(r["mask"], default: .max),
            character: character, vehicle: vehicle, terrain: n.terrain != nil,
            contacts: wantsContacts || handlers.contains("physicsContactBegin3d") || handlers.contains("physicsContactEnd3d"),
            layered: layer != nil)
        let (parts, vertices) = pieces(n, in: scene, hull: r["shape"]?.asString == "hull", setup: setup)
        let input = LoomRustPacket(n.bodySpec).bytes
        let info = world.modifyWorld {
            loom_scene_body($0, setup, input, input.count, parts, parts.count, vertices, vertices.count)
        }
        let body = info.id
        guard body >= 0, let type = P3BodyType(rawValue: info.kind) else { return false }
        if let terrain = n.terrain {
            terrain.colliderScale = Self.worldScale(n.world) * n.size
            let grid = terrain.grid
            let scale = terrain.colliderScale
            let sd = P3ShapeDef(density: info.density, friction: info.friction, restitution: info.restitution,
                                isSensor: info.sensor, enableEvents: info.events, category: info.category, mask: info.mask,
                                position: F3(grid.originX, 0, grid.originZ) * scale)
            let ranges = terrain.edited.isEmpty ? terrain.asset.initialRanges : nil
            guard let samples = grid.samples else {
                world.destroyBody(body)
                return false
            }
            terrain.colliderShapes = world.addHeightfield(body, samples: samples, cell: F3(grid.cell, 1, grid.cell) * scale,
                                                         definition: sd, initialRanges: ranges)
            guard !terrain.colliderShapes.isEmpty else {
                world.destroyBody(body)
                return false
            }
        }
        if character && info.half.x > 0 { characters.insert(body) }
        if vehicle { vehicles[body] = P3Vehicle() }
        hasBreakableBodies = hasBreakableBodies || info.breakImpulse > 0
        if info.extended || !fields.isEmpty || !deformables.isEmpty {
            extended[body] = P3ExtendedBody(category: info.category, gravityScale: info.gravityScale, breakImpulse: info.breakImpulse)
        }
        n.body = body
        n.bodyType = type
        let constant = info.constant
        n.driven = type == .dynamic || (type == .kinematic && constant) || characters.contains(body)
        n.follows = type == .kinematic && !constant && !characters.contains(body)
        n.bodyPos = pose.p
        n.bodyRot = pose.q
        n.bodyAwake = type != .static
        n.jointsPending = true
        n.jointsDirty = true
        if Int(body) >= owners.count { owners.append(contentsOf: repeatElement(nil, count: Int(body) + 1 - owners.count)) }
        owners[Int(body)] = n
        n.liveIndex = live.count
        live.append(n)
        return true
    }

    func destroy(_ n: Node3D) {
        if n.body >= 0 {
            characters.remove(n.body)
            vehicles[n.body] = nil
            if !jointBodies.isEmpty {
                var dropped: [(Int32, JointInfo)] = []
                for (j, info) in jointBodies where info.owner !== n && (info.a == n.body || info.b == n.body) {
                    dropped.append((j, info))
                }
                for (j, info) in dropped {
                    world.destroyJoint(j)
                    jointBodies[j] = nil
                    if let other = info.owner {
                        other.joints.removeAll { $0 == j }
                        other.jointsPending = true
                    }
                }
            }
            for j in n.joints { jointBodies[j] = nil }
            if case let .rigid(body, _, _, _) = grabbed, body == n.body { grabbed = nil }
            extended[n.body] = nil
            world.destroyBody(n.body)
            if Int(n.body) < owners.count { owners[Int(n.body)] = nil }
        }
        n.body = -1
        n.joints.removeAll()
        n.driven = false
        n.follows = false
        n.bodyAwake = false
        let i = n.liveIndex
        if i >= 0 && i < live.count && live[i] === n {
            let last = live.removeLast()
            if last !== n {
                live[i] = last
                last.liveIndex = i
            }
        }
        n.liveIndex = -1
    }

    struct JointInfo {
        weak var owner: Node3D?
        var a: Int32
        var b: Int32
        var angular: Bool
        var sign: Float = 1
        var breakImpulse: Float = 0
        var slot: Int = 0
    }

    var jointBodies: [Int32: JointInfo] = [:]

    func setMotor(_ n: Node3D, _ speed: Float) {
        for j in n.joints {
            guard let info = jointBodies[j] else { continue }
            world.setMotorSpeed(j, info.sign * (info.angular ? speed * .pi / 180 : speed))
        }
        kicked = true
    }

    func removeAll() {
        characters.removeAll()
        navAgents.removeAll()
        vehicles.removeAll()
        wheelNodes.removeAll()
        for n in live where n.body >= 0 {
            world.destroyBody(n.body)
            n.body = -1
            n.liveIndex = -1
            n.joints.removeAll()
            n.driven = false
            n.follows = false
        }
        for model in deformables { model.node.deformedMesh = nil; model.node.driven = false }
        deformables.removeAll()
        extended.removeAll()
        hasBreakableBodies = false
        grabbed = nil
        live.removeAll()
        owners.removeAll()
        jointBodies.removeAll()
        if ground >= 0 { world.destroyBody(ground); ground = -1 }
    }

    // MARK: joints

    func groundBody() -> Int32 {
        if ground < 0 { ground = world.createBody(P3BodyDef(type: .static)) }
        return ground
    }

    func buildJoints(_ scene: Scene3DModel) {
        for n in live where n.jointsPending && n.body >= 0 {
            if n.jointsDirty {
                for j in n.joints { world.destroyJoint(j); jointBodies[j] = nil }
                n.joints.removeAll()
                n.jointsDirty = false
            }
            var existing = Set<Int>()
            for j in n.joints {
                if let slot = jointBodies[j]?.slot { existing.insert(slot) }
            }
            n.jointsPending = false
            guard let list = n.jointSpec.asList else { continue }
            for (slot, spec) in list.prefix(16).enumerated() where !n.brokenJoints.contains(slot) && !existing.contains(slot) {
                guard case let .record(r) = spec else { continue }
                var target: Node3D?
                if let id = r["to"]?.asString, !id.isEmpty {
                    guard let t = scene.node(id), t.body >= 0, t !== n else {
                        n.jointsPending = true
                        continue
                    }
                    target = t
                }
                if target == nil, let kind = r["kind"]?.asString, kind == "gear" || kind == "pulley" { continue }
                guard world.jointCount < limits.maxJoints else { break }
                let b = target?.body ?? groundBody()
                guard b >= 0 else { continue }
                let bytes = LoomRustPacket(spec).bytes
                let joint = world.installJoint { handle in
                    let info = loom_scene_joint(handle, bytes, bytes.count, n.body, b)
                    if info.id >= 0 {
                        jointBodies[info.id] = JointInfo(owner: n, a: n.body, b: b, angular: info.angular,
                                                        sign: info.sign, breakImpulse: info.breakImpulse, slot: slot)
                    }
                    return info.id
                }
                if joint >= 0 { n.joints.append(joint) }
            }
        }
        stats.joints = world.jointCount
    }

    // MARK: step

    func place(_ n: Node3D, _ pose: P3Transform) {
        guard n.body >= 0 else { return }
        let cur = world.transform(n.body)
        guard simd_distance_squared(cur.p, pose.p) > 1e-12 || abs(simd_dot(cur.q.vector, pose.q.vector)) < 1 - 1e-7 else { return }
        world.setTransform(n.body, position: pose.p, rotation: pose.q)
        n.bodyPos = pose.p
        n.bodyRot = pose.q
    }

    func placeStaticTweens() {
        staticTweens = 0
        for n in live where n.poseDirty {
            place(n, docPose(n))
            n.poseDirty = n.tweenStart >= 0
            if n.poseDirty { staticTweens += 1 }
        }
        for model in deformables { wakeDeformable(model) }
    }

    func follow(_ h: Float) {
        for n in live where n.follows && n.body >= 0 {
            let target = docPose(n)
            let cur = world.transform(n.body), linear = world.linearVelocity(n.body), angular = world.angularVelocity(n.body)
            let v = (target.p - cur.p) / h
            var dq = target.q * cur.q.conjugate
            if dq.real < 0 { dq = simd_quatf(vector: -dq.vector) }
            let angle = dq.angle
            let w = angle > 1e-6 ? dq.axis * (angle / h) : F3(0, 0, 0)
            if v != linear { world.setLinearVelocity(n.body, v) }
            if w != angular { world.setAngularVelocity(n.body, w) }
        }
    }

    func layerBits(_ v: Value?) -> UInt32? {
        LoomGameValues.layerBits(v, names: &layerNames, limit: 27)
    }

    func dispatchEvents(in scene: Scene3DModel, _ send: (String, [Value]) -> Void) {
        guard !contacts.isEmpty || !sensors.isEmpty || !notes.isEmpty else { return }
        let pending = notes
        notes.removeAll(keepingCapacity: true)
        eventIds.removeAll(keepingCapacity: true)
        for c in contacts {
            let a = c.a.map { scene.idOf($0) } ?? "", b = c.b.map { scene.idOf($0) } ?? ""
            if a.isEmpty && b.isEmpty { continue }
            eventIds.append(("collide3d", a, b, Scene3DModel.rounded(c.speed)))
        }
        for (sensor, other) in sensors {
            eventIds.append(("sensor3d", sensor.map { scene.idOf($0) } ?? "", other.map { scene.idOf($0) } ?? "", .null))
        }
        contacts.removeAll(keepingCapacity: true)
        sensors.removeAll(keepingCapacity: true)
        for (name, a, b, speed) in eventIds {
            send(name, name == "collide3d" ? [.string(a), .string(b), speed] : [.string(a), .string(b)])
        }
        eventIds.removeAll(keepingCapacity: true)
        for (name, args) in pending { send(name, args) }
    }

    func applyTiming(_ r: LoomRecord?, trust: LoomTrust, fixedTicking: Bool, ticksPerSecond: Double) {
        if let names = r?["layers"]?.asList, layerNames.isEmpty {
            layerNames = names.prefix(27).compactMap { $0.asString }
        }
        let timeScale = r?["timeScale"]?.asDouble ?? 1
        setTiming(timeScale: trust == .untrusted ? min(1, timeScale) : timeScale, tickHz: r?["tickHz"]?.asDouble, ticking: fixedTicking, cap: ticksPerSecond)
    }

    func setTiming(timeScale: Double, tickHz: Double?, ticking: Bool, cap: Double) {
        clock.setTimeScale(timeScale)
        clock.maxSteps = min(16, ScenePhysics.maxStepsPerFrame * max(1, Int(clock.timeScale.rounded(.up))))
        tickEvery = ticking ? LoomFixedClock.ticksEvery(hz: clock.hz, tickHz: min(tickHz ?? 60, cap > 0 ? cap : 1000)) : Int.max
    }

    func walkCharacter(_ body: Int32, _ v: F3) {
        guard characters.contains(body) else { return }
        loom_character_walk(world.handle, body, v.x, v.z)
        world.wake(body)
        kicked = true
    }

    func jumpCharacter(_ body: Int32, _ speed: Float?) {
        guard characters.contains(body) else { return }
        loom_character_jump(world.handle, body, speed ?? 0, speed == nil)
        world.wake(body)
        kicked = true
    }

    func advance(_ dt: Double) -> Bool {
        let h = clock.dt
        let due = clock.advance(min(max(dt, 0), 0.1))
        var steps = 0
        contacts.removeAll(keepingCapacity: true)
        sensors.removeAll(keepingCapacity: true)
        let t0 = DispatchTime.now().uptimeNanoseconds
        while steps < due {
            if let tick = fixedTick, (clock.steps - Int64(due - steps)) % Int64(tickEvery) == 0 {
                tickTime = clock.time - Double(due - steps - 1) * h
                tick()
                tickTime = nil
            }
            if followers > 0 { follow(Float(h)) }
            if !fields.isEmpty { applyFields() }
            if grabbed != nil { applyGrab() }
            if !navAgents.isEmpty { stepNavAgents(Float(h)) }
            world.step(Float(h), substeps: ScenePhysics.substeps)
            collectNotes()
            kicked = false
            steps += 1
            if wantsContacts {
                for e in world.beginContactEvents where contacts.count < ScenePhysics.maxEventsPerFrame {
                    contacts.append(ContactNote(a: owner(e.bodyA), b: owner(e.bodyB), speed: e.speed))
                }
            }
            if wantsSensors {
                for e in world.sensorBeginEventsList where sensors.count < ScenePhysics.maxEventsPerFrame {
                    let first = world.isSensor(e.shapeA)
                    sensors.append((owner(first ? e.bodyA : e.bodyB), owner(first ? e.bodyB : e.bodyA)))
                }
            }
        }
        advanceDeformables(min(max(dt, 0), 0.1) * (clock.paused ? 0 : clock.timeScale))
        stats.steps += steps
        if steps > 0 { stats.lastStepMs = Double(DispatchTime.now().uptimeNanoseconds - t0) / 1e6 / Double(steps) }
        stats.paused = world.watchdog.paused
        let alpha = clock.alpha
        var awake = 0
        for n in live where n.driven && n.body >= 0 {
            let isAwake = world.isAwake(n.body)
            guard isAwake || n.bodyAwake else { continue }
            let xf = world.interpolatedTransform(n.body, alpha: isAwake ? alpha : 1)
            n.bodyPos = xf.p
            n.bodyRot = xf.q
            if isAwake != n.bodyAwake { note(isAwake ? "physicsWake3d" : "physicsSleep3d", [.string(n.id)]) }
            n.bodyAwake = isAwake
            if isAwake { awake += 1 }
        }
        if !vehicles.isEmpty { drawWheels() }
        stats.awake = awake + deformables.filter { !$0.body.sleeping }.count
        return steps > 0
    }

    func reset(_ scene: Scene3DModel) {
        navAgents.removeAll()
        for n in scene.nodes where n.physicsBroken || n.deformedMesh != nil {
            n.bodyDirty = true
            n.driven = false
        }
        for n in live { n.bodyDirty = true }
        for n in live where n.driven { n.driven = false }
        scene.update()
        sync(scene)
    }
}

extension Value {
    var asRecord: LoomRecord? {
        if case let .record(r) = self { return r }
        return nil
    }
}
