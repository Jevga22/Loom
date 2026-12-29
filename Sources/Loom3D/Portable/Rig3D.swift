import CLoomBridge
import Foundation
import LoomBridge
import LoomSIMD
import LoomCore

struct RigFootIK: Equatable {
    var feet: [String] = []
    var weight: Float = 1
    var maxStep: Float = 0.45
    var align = true
    var events = true
    var tilt: Float = 35
    var dust: UInt32?
}

struct RigLookAt: Equatable {
    var point: F3?
    var node: String?
    var joints: [String] = ["head", "neck"]
    var eyes: [String] = []
    var weight: Float = 1
    var limits = SIMD2<Float>(70, 40)
    var smoothing: Float = 0.15
}

struct RigSpring: Equatable {
    var joints: [String] = []
    var stiffness: Float = 0.6
    var damping: Float = 0.2
    var gravity = F3(0, -0.6, 0)
    var sceneWind = false
    var wind = F3.zero
}

struct RigLocomotion: Equatable {
    var walk = ""
    var run: String?
    var idle: String?
    var speeds = SIMD2<Float>(1.2, 2.8)
    var lean: Float = 1
    var leanJoint: String?
    var face = false
    var turn: Float = 10
    var blend: Float = 0.25
}

struct RigSpec: Equatable {
    var footIK: RigFootIK?
    var lookAt: RigLookAt?
    var springs: [RigSpring] = []
    var locomotion: RigLocomotion?

    static let maxFeet = 4
    static let maxChains = 8
    static let maxChainJoints = 12
    static let maxLookJoints = 4

    private static let lock = NSLock()
    private static var recent: [(bytes: [UInt8], spec: RigSpec)] = []

    static func parse(_ record: LoomRecord) -> RigSpec? {
        let fields = ["footIK", "lookAt", "springs", "locomotion"].map { record[$0] ?? .null }
        guard fields.contains(where: { $0 != .null }) else { return nil }
        let packet = LoomRustPacket(.list(fields), compact: true).bytes
        if let hit = lock.withLock({ recent.first { $0.bytes == packet }?.spec }) { return hit }
        let result = loom_rig_settings(packet, packet.count)
        guard let data = try? result.names.bytes() else { return nil }
        var reader = LoomRustReader(data)
        func names() -> [String] {
            reader.items { $0.text().map { String($0.prefix(64)) } } ?? []
        }
        func optional(_ limit: Int) -> String? {
            reader.value()?.asString.map { String($0.prefix(limit)) }
        }
        var spec = RigSpec()
        let p = result.options
        if p.foot {
            spec.footIK = RigFootIK(feet: names(), weight: p.footWeight, maxStep: p.step, align: p.align,
                                    events: p.events, tilt: p.tilt, dust: p.hasDust ? p.dust : nil)
        }
        if p.look {
            spec.lookAt = RigLookAt(point: p.hasPoint ? p.point.vector : nil, node: optional(200), joints: names(), eyes: names(),
                                    weight: p.lookWeight, limits: SIMD2(p.limits.0, p.limits.1), smoothing: p.smoothing)
        }
        if p.chains > 0 {
            let c = p.springs
            spec.springs = [c.0, c.1, c.2, c.3, c.4, c.5, c.6, c.7].prefix(p.chains).map {
                RigSpring(joints: names(), stiffness: $0.stiffness, damping: $0.damping, gravity: $0.gravity.vector,
                          sceneWind: $0.scene_wind != 0, wind: $0.wind.vector)
            }
        }
        if p.locomotion {
            guard let walk = reader.text() else { return nil }
            spec.locomotion = RigLocomotion(walk: String(walk.prefix(64)), run: optional(64), idle: optional(64),
                                            speeds: SIMD2(p.speeds.0, p.speeds.1), lean: p.lean, leanJoint: reader.value()?.asString,
                                            face: p.face, turn: p.turn, blend: p.blend)
        }
        guard reader.isAtEnd else { return nil }
        if packet.count <= 4096 {
            lock.withLock {
                if recent.count == 4 { recent.removeFirst() }
                recent.append((packet, spec))
            }
        }
        return spec
    }
}

extension F3 {
    func clamped(lowerBound: F3, upperBound: F3) -> F3 { simd_min(simd_max(self, lowerBound), upperBound) }
}

extension LoomRigMatrix {
    init(_ matrix: M4) {
        self.init(columns: (.init(matrix[0]), .init(matrix[1]), .init(matrix[2]), .init(matrix[3])))
    }
}

private extension LoomRigSpring {
    init(_ spring: RigSpring) {
        self.init(stiffness: spring.stiffness, damping: spring.damping, gravity: .init(spring.gravity),
                  wind: .init(spring.wind), scene_wind: spring.sceneWind ? 1 : 0)
    }
}

private extension LoomRigOptionalFloat {
    init(_ value: Float?) { self.init(value: value ?? 0, present: value == nil ? 0 : 1) }
}

enum RigMath {
    static let identity = simd_quatf(ix: 0, iy: 0, iz: 0, r: 1)

    static func translation(_ matrix: M4) -> F3 { F3(matrix.columns.3.x, matrix.columns.3.y, matrix.columns.3.z) }

    static func point(_ matrix: M4, _ point: F3) -> F3 {
        let transformed = matrix * F4(point, 1)
        return F3(transformed.x, transformed.y, transformed.z)
    }

    static func normalized(_ value: F3, _ fallback: F3) -> F3 {
        let length = simd_length(value)
        return length > 1e-8 && length.isFinite ? value / length : fallback
    }

    static func fromTo(_ from: F3, _ to: F3) -> simd_quatf {
        simd_quatf(vector: loom_rig_from_to(.init(from), .init(to)).vector)
    }

    static func limited(_ value: simd_quatf, maxAngle: Float) -> simd_quatf {
        let angle = value.angle
        guard angle > maxAngle, angle > 1e-6 else { return value }
        return simd_slerp(identity, value, maxAngle / angle)
    }
}

struct RigNode3D {
    var instance: M4
    var position: F3
    var speed: Float?
}

final class CharacterRig3D {
    struct Leg {
        var name: String
        var offset: Float = 0
        var normal = F3(0, 1, 0)
        var contact = true
    }

    struct Chain {
        var joints: [Int]
        var tails: [F3] = []
        var previous: [F3] = []
        var rootWorld = F3.zero
        var spec: RigSpring
    }

    struct GroundHit {
        var height: Float
        var normal: F3
    }

    private(set) var spec: RigSpec
    private var boundAsset: ObjectIdentifier?
    private weak var playbackPlayer: AnimationPlayer3D?
    private var object: LoomBridgeObject?
    private var springSources: [Int] = []
    private(set) var legs: [Leg] = []
    private var boundSprings: [RigSpring] = []
    private var pelvisOffset: Float = 0
    private var lookYaw: Float = 0
    private var lookPitch: Float = 0
    private var lookWeight: Float = 0
    private var springClock: Float = 0

    private(set) var velocity = F3.zero
    private(set) var speed: Float = 0
    private(set) var moving = false
    private(set) var heading: Float = 0
    private(set) var yawOffset: Float = 0
    private var walkClip = -1
    private var runClip = -1
    private var idleClip = -1

    private var poseOutput: [LoomRigPose] = []
    private var hitInput: [LoomRigHit] = []

    var instance = M4(diagonal: F4(1, 1, 1, 1))
    var pendingDt: Float = 0
    var time: Float = 0
    var sceneWind = F3.zero
    var lookTarget: F3?
    var probe: ((_ x: Float, _ z: Float, _ top: Float, _ bottom: Float) -> GroundHit?)?
    private(set) var active = false
    var footsteps: [F3] = []

    init(spec: RigSpec) { self.spec = spec }

    var chains: [Chain] {
        guard let object, !boundSprings.isEmpty else { return [] }
        var bindings = [LoomRigSpringBinding](repeating: .init(), count: RigSpec.maxChains)
        var states = [LoomRigChain](repeating: .init(), count: RigSpec.maxChains)
        guard object.use({ loom_rig_spring_bindings($0, &bindings, bindings.count) == LOOM_BRIDGE_DONE &&
                           loom_rig_chains($0, &states, states.count) == LOOM_BRIDGE_DONE }) else { return [] }
        return zip(bindings, states).compactMap { binding, state in
            guard binding.link_count > 0 else { return nil }
            let b = binding.links
            let joints = [b.0, b.1, b.2, b.3, b.4, b.5, b.6, b.7, b.8, b.9, b.10].prefix(Int(binding.link_count)).map { Int($0.joint) }
            let l = state.links
            let links = [l.0, l.1, l.2, l.3, l.4, l.5, l.6, l.7, l.8, l.9, l.10].prefix(Int(state.link_count))
            return Chain(joints: joints + [Int(binding.end)], tails: links.map(\.tail.vector), previous: links.map(\.previous.vector),
                         rootWorld: state.root.vector, spec: boundSprings[Int(binding.source)])
        }
    }

    func update(spec next: RigSpec) {
        guard next != spec else { return }
        let springsChanged = next.springs != spec.springs
        let rebind = next.footIK?.feet != spec.footIK?.feet || next.lookAt?.joints != spec.lookAt?.joints || next.lookAt?.eyes != spec.lookAt?.eyes
            || next.springs.map(\.joints) != spec.springs.map(\.joints) || next.locomotion?.walk != spec.locomotion?.walk
            || next.locomotion?.run != spec.locomotion?.run || next.locomotion?.idle != spec.locomotion?.idle || next.locomotion?.leanJoint != spec.locomotion?.leanJoint
        spec = next
        if rebind {
            boundAsset = nil
        } else if springsChanged, boundAsset != nil, let object {
            let springs = springSources.map { LoomRigSpring(next.springs[$0]) }
            if withExtendedLifetime(object, { loom_rig_update_springs(object.id, springs, springs.count) == LOOM_BRIDGE_DONE }) {
                boundSprings = springSources.map { next.springs[$0] }
            }
        }
    }

    func bind(_ asset: Model3DAsset) {
        let id = ObjectIdentifier(asset)
        guard boundAsset != id else { return }
        boundAsset = nil
        legs = []
        boundSprings = []
        springSources = []
        walkClip = -1
        runClip = -1
        idleClip = -1

        let skeleton = asset.skeleton
        let joints = skeleton?.joints ?? []
        func named(_ name: String) -> Int? { skeleton?.jointIndex(named: name) }
        let pelvis = ["hips", "pelvis", "Hips", "Pelvis", "mixamorig:Hips"].lazy.compactMap(named).first
        let loco = spec.locomotion
        let spine = ["spine_1", "spine", "spine1", "Spine", "chest", "torso", "mixamorig:Spine"]
        let lean = loco.map { $0.leanJoint.flatMap(named) ?? spine.lazy.compactMap(named).first ?? -1 }
        let feet = (spec.footIK?.feet ?? []).prefix(RigSpec.maxFeet)
        let look = (spec.lookAt?.joints ?? []).prefix(RigSpec.maxLookJoints)
        let eyes = (spec.lookAt?.eyes ?? []).prefix(2)
        let targets = LoomRigTargets(pelvis: Int32(pelvis ?? -1), lean_joint: Int32(lean ?? -1), locomotion: loco == nil ? 0 : 1,
                                     foot_count: UInt32(feet.count), look_count: UInt32(look.count), eye_count: UInt32(eyes.count))
        func index(_ name: String) -> UInt32 { named(name).map(UInt32.init) ?? .max }
        var indices = feet.map(index) + look.map(index) + eyes.map(index)
        let springs = spec.springs.prefix(RigSpec.maxChains).map { spring in
            let path = spring.joints.prefix(RigSpec.maxChainJoints)
            indices.append(contentsOf: path.map(index))
            return LoomRigSpringInput(joint_count: UInt32(path.count), spring: .init(spring))
        }
        let result = withExtendedLifetime((object, asset)) {
            loom_rig_attach(object?.id ?? 0, asset.poses?.id ?? 0, targets, indices, indices.count, springs, springs.count)
        }
        guard result.object.state == LOOM_BRIDGE_DONE else {
            pendingDt = 0
            active = false
            return
        }
        if object == nil { object = try? LoomBridgeObject(result.object) }
        let f = result.feet
        legs = [f.0, f.1, f.2, f.3].prefix(Int(result.foot_count)).map { Leg(name: joints[Int($0)].name) }
        springSources = springs.indices.filter { result.sources & (1 << $0) != 0 }
        if let loco, skeleton != nil {
            walkClip = asset.clipIndexByName[loco.walk] ?? -1
            runClip = loco.run.flatMap { asset.clipIndexByName[$0] } ?? -1
            idleClip = loco.idle.flatMap { asset.clipIndexByName[$0] } ?? -1
        }
        pelvisOffset = 0
        springClock = 0
        poseOutput = [LoomRigPose](repeating: .init(), count: joints.count)
        boundSprings = springSources.map { spec.springs[$0] }
        boundAsset = id
    }

    func step(node: RigNode3D, player: AnimationPlayer3D, dt: Float, docClip: String?) {
        bind(player.asset)
        instance = node.instance
        if let object, boundAsset == ObjectIdentifier(player.asset) {
            pendingDt += dt
            stepLocomotion(object, node: node, player: player, dt: dt, docClip: docClip)
        }
        player.markPoseDirty()
        player.evaluatePose()
    }

    func releaseLocomotion(speed: Float?, player: AnimationPlayer3D) {
        guard let object, playbackPlayer === player else { return }
        let playback = withExtendedLifetime(object) { loom_rig_release_locomotion(object.id, .init(speed)) }
        updatePlayback(playback, player: player)
    }

    private func stepLocomotion(_ object: LoomBridgeObject, node: RigNode3D, player: AnimationPlayer3D, dt: Float, docClip: String?) {
        let loco = spec.locomotion
        let managed = docClip == nil || docClip == loco?.walk || docClip == loco?.run || docClip == loco?.idle
        let input = LoomRigLocomotion(position: .init(node.position), instance: .init(instance), dt: dt,
                                      walk_speed: loco?.speeds.x ?? 0, run_speed: loco?.speeds.y ?? 0,
                                      lean: loco?.lean ?? 0, turn: loco?.turn ?? 0, playback_speed: .init(node.speed),
                                      walk_duration: .init(walkClip >= 0 ? player.asset.clips[walkClip].duration : nil),
                                      run_duration: .init(runClip >= 0 ? player.asset.clips[runClip].duration : nil),
                                      enabled: loco == nil ? 0 : 1, face: loco?.face == true ? 1 : 0,
                                      managed: managed ? 1 : 0, idle_available: idleClip >= 0 ? 1 : 0)
        let output = withExtendedLifetime(object) { loom_rig_step_locomotion(object.id, input) }
        guard output.state == LOOM_BRIDGE_DONE else { return }
        velocity = output.velocity.vector
        speed = output.speed
        moving = output.moving != 0
        heading = output.heading
        yawOffset = output.yaw_offset
        if output.playback.changed != 0 { playbackPlayer = player }
        updatePlayback(output.playback, player: player)
    }

    private func updatePlayback(_ playback: LoomRigPlayback, player: AnimationPlayer3D) {
        guard playback.changed != 0 else { return }
        if playback.walk != 0 {
            if player.clipIndex != walkClip || !player.playing, let loco = spec.locomotion {
                player.play(clip: loco.walk, loop: true, blend: loco.blend)
            }
            player.setLocomotionBlend(clip: runClip, weight: playback.run_weight)
        } else {
            player.setLocomotionBlend(clip: -1, weight: 0)
            if playback.idle != 0, player.clipIndex != idleClip, let idle = spec.locomotion?.idle {
                player.play(clip: idle, loop: true, blend: spec.locomotion?.blend ?? 0)
            }
        }
        player.setSpeed(playback.speed)
    }

    @discardableResult
    func apply(to player: AnimationPlayer3D) -> Bool {
        guard player.asset.skeleton != nil, boundAsset == ObjectIdentifier(player.asset) else { return false }
        let dt = pendingDt
        pendingDt = 0
        guard let object else { return false }
        let frame = preparePose(dt: dt)
        let result: LoomRigResult
        if let probe, !legs.isEmpty, (spec.footIK?.weight ?? 0) > 0 {
            let output = withExtendedLifetime(object) { loom_rig_prepare(object.id, frame, player.local, player.local.count) }
            guard output.state == LOOM_BRIDGE_DONE else { return false }
            let q = output.queries
            hitInput.removeAll(keepingCapacity: true)
            for query in [q.0, q.1, q.2, q.3].prefix(Int(output.count)) {
                let hit = probe(query.x, query.z, query.top, query.bottom)
                hitInput.append(LoomRigHit(height: hit?.height ?? 0, normal: .init(hit?.normal ?? .zero), present: hit == nil ? 0 : 1))
            }
            result = withExtendedLifetime(object) { loom_rig_finish(object.id, hitInput, hitInput.count, &poseOutput, poseOutput.count) }
        } else {
            result = withExtendedLifetime(object) { loom_rig_apply(object.id, frame, player.local, player.local.count, &poseOutput, poseOutput.count) }
        }
        guard result.state == LOOM_BRIDGE_DONE else { return false }
        readPose(result, player, dt: dt)
        let count = player.globalPose.count
        return object.use { loom_rig_globals($0, &player.globalPose, count) == LOOM_BRIDGE_DONE }
    }

    private func preparePose(dt: Float) -> LoomRigFrame {
        let ik = spec.footIK
        let look = spec.lookAt
        return LoomRigFrame(instance: .init(instance), dt: dt, time: time, scene_wind: .init(sceneWind),
                            look_target: .init(lookTarget ?? .zero),
                            foot_ik: .init(weight: ik?.weight ?? 0, max_step: ik?.maxStep ?? 0, tilt: ik?.tilt ?? 0,
                                           enabled: ik == nil ? 0 : 1, align: ik?.align == true ? 1 : 0,
                                           track_contact: ik?.events == true || ik?.dust != nil ? 1 : 0),
                            look: .init(weight: look?.weight ?? 0, smoothing: look?.smoothing ?? 0,
                                        yaw_limit: look?.limits.x ?? 0, pitch_limit: look?.limits.y ?? 0, enabled: look == nil ? 0 : 1),
                            has_look_target: lookTarget == nil ? 0 : 1)
    }

    private func readPose(_ result: LoomRigResult, _ player: AnimationPlayer3D, dt: Float) {
        active = result.active != 0
        pelvisOffset = result.pelvis_offset
        lookYaw = result.look_yaw
        lookPitch = result.look_pitch
        lookWeight = result.look_weight
        springClock = result.spring_clock
        let l = result.legs
        for (i, leg) in zip(legs.indices, [l.0, l.1, l.2, l.3]) {
            legs[i].offset = leg.offset
            legs[i].normal = leg.normal.vector
            legs[i].contact = leg.contact != 0
            if moving, dt > 0, leg.has_landed != 0, let ik = spec.footIK {
                if ik.events, player.pendingEvents.count < 16 { player.pendingEvents.append(("footstep", legs[i].name)) }
                if ik.dust != nil, footsteps.count < 8 { footsteps.append(leg.landed.vector) }
            }
        }
        swap(&player.local, &poseOutput)
    }
}
