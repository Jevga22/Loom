import CLoomBridge
import LoomBridge
import Foundation
import LoomCore
import LoomGame
import LoomSIMD

final class SceneCameraRig {
    private let state = try? LoomBridgeObject(loom_camera_rig())
    private(set) var position = F3.zero
    private(set) var active = false
    private var needsVelocity = false

    func configure(_ input: [UInt8], following: Bool, reset: Bool, seed: UInt64) -> LoomCameraSettings? {
        active = active || following
        let settings = state?.use { loom_camera_configure($0, input, input.count, seed, following, reset) }
        needsVelocity = settings?.needsVelocity == true
        return settings
    }

    func command(_ args: [Value], shake: Bool) {
        let input = LoomRustPacket(.list(args)).bytes
        state?.use { loom_camera_command($0, input, input.count, shake) }
        active = true
    }

    func step(target: F3, velocity: F3, dt: Float) {
        position = state?.use { loom_camera_step($0, .init(target), .init(velocity), dt).vector } ?? .zero
    }

    func look(_ camera: SceneCamera3D, node: Node3D?, physics: ScenePhysics?, dt: Double, preview: Bool) -> LoomCameraLook? {
        var velocity: F3?
        if needsVelocity, let n = node, let world = physics?.world, n.body >= 0, world.isValid(n.body) { velocity = world.linearVelocity(n.body) }
        return state?.use {
            loom_camera_look($0, .init(camera.position), .init(camera.target), camera.fov, .init(node?.worldPosition ?? .zero),
                             .init(velocity ?? .zero), node != nil, velocity != nil, dt, preview)
        }
    }
}

extension Scene3DGame {
    static let actionNames: Set<String> = ["g3d.cameraShake", "g3d.setCamera", "g3d.navigate"]
    static let queryNames: Set<String> = ["g3d.navPath", "g3d.navNearest", "g3d.path", "g3d.reachable", "g3d.nearestFree"]

    func look(_ camera: SceneCamera3D, in scene: Scene3DModel, physics: ScenePhysics?, after dt: Double, preview: Bool) -> (F3, F3, F3, Float) {
        guard rig.active, let view = rig.look(camera, node: camera.follow.isEmpty ? nil : scene.node(camera.follow), physics: physics, dt: dt, preview: preview)
        else { return (camera.position, camera.target, F3(0, 1, 0), camera.fov) }
        if !preview { followSettled = view.settled }
        return (view.eye.vector, view.target.vector, view.up.vector, view.fov)
    }

    func query(_ name: String, _ args: [Value], in scene: Scene3DModel, trust: LoomTrust, now: Double) -> Value? {
        func num(_ i: Int) -> Float? { args.clampedFloat(at: i, limit: 1e6) }
        func place(_ p: F3) -> Value { .list([Scene3DModel.rounded(p.x), Scene3DModel.rounded(p.y), Scene3DModel.rounded(p.z)]) }
        switch name {
        case "g3d.navPath":
            guard let x1 = num(0), let y1 = num(1), let z1 = num(2), let x2 = num(3), let y2 = num(4), let z2 = num(5),
                  let path = navPath(scene, F3(x1, y1, z1), F3(x2, y2, z2)) else { return .null }
            return .list(path.map(place))
        case "g3d.navNearest":
            guard let x = num(0), let y = num(1), let z = num(2), let hit = navMesh(scene)?.nearest(F3(x, y, z)) else { return .null }
            return place(hit.point)
        default:
            return queryNav(name, args, scene: scene, trust: trust, now: now)
        }
    }

    func applyCommand(_ name: String, _ args: [Value], in scene: Scene3DModel, physics: ScenePhysics?) -> (awake: Bool, redraw: Bool)? {
        func num(_ i: Int) -> Float? { args.clampedFloat(at: i, limit: 1e6) }
        switch name {
        case "g3d.cameraShake", "g3d.setCamera":
            rig.command(args, shake: name == "g3d.cameraShake")
            if name == "g3d.cameraShake" { followSettled = false }
            return (false, true)
        case "g3d.navigate":
            guard let id = args.first?.asString, let x = num(1), let y = num(2), let z = num(3),
                  let ph = physics, let n = scene.node(id), n.body >= 0, ph.characters[n.body] != nil else { return (false, false) }
            guard let path = navPath(scene, ph.world.transform(n.body).p, F3(x, y, z)) else {
                if ph.navAgents.removeValue(forKey: n.body) != nil { ph.walkCharacter(n.body, .zero) }
                return (false, false)
            }
            guard ph.navAgents[n.body] != nil || ph.navAgents.count < ScenePhysics.maxNavAgents else { return (false, false) }
            ph.navAgents[n.body] = P3NavAgent(path: path, index: 0, speed: max(0.01, min(50, num(4) ?? 3)), id: id)
            ph.world.wake(n.body)
            ph.kicked = true
            return (true, false)
        default:
            return nil
        }
    }
}
