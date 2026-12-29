import CLoomBridge
import Foundation
import LoomCore
import LoomSIMD

struct SceneCamera3D: Equatable {
    var kind = "perspective", fov: Float = 50, size: Float = 10
    var position = F3(0, 6, 10), target = F3(0, 0, 0)
    var follow = "", offset = F3(0, 7, 7)
    var smoothing: Float = 0.15, ortho = false, shift = SIMD2<Float>(0, 0)

    init(_ value: Value? = nil, rig: SceneCameraRig? = nil, seed: UInt64 = 1, previous: String = "") {
        guard value != nil || rig != nil else { return }
        let fields = value?.asRecord
        kind = fields?["case"]?.asString ?? (value?.asString == "ortho" ? "ortho" : "perspective")
        if kind == "follow" { follow = fields?["_0"]?.asString ?? fields?["id"]?.asString ?? "" }
        let input = LoomRustPacket(value ?? .null).bytes
        let c = rig?.configure(input, following: !follow.isEmpty, reset: previous != follow, seed: seed)
            ?? loom_camera_configure(0, input, input.count, seed, !follow.isEmpty, false)
        (position, target, offset) = (c.position.vector, c.target.vector, c.offset.vector)
        (smoothing, fov, ortho) = (c.smoothing, c.lens.fov, c.lens.ortho > 0)
        if ortho { size = c.lens.ortho }
        shift = SIMD2(c.lens.shift_x, c.lens.shift_y)
    }

    func lens(_ fov: Float) -> LoomSceneLens {
        LoomSceneLens(shift_x: shift.x, shift_y: shift.y, fov: fov, ortho: ortho ? size : 0)
    }

    func projection(distance: Float, aspect: Float, fov: Float) -> M4 {
        loom_scene_lens(lens(fov), distance, aspect).matrix
    }

    static func ray(through point: CGPoint, in size: CGSize, viewProj: M4) -> (origin: F3, direction: F3)? {
        guard size.width > 0, size.height > 0 else { return nil }
        let x = Float(point.x / size.width) * 2 - 1, y = 1 - Float(point.y / size.height) * 2
        let inverse = viewProj.inverse
        let a = inverse * F4(x, y, 0, 1), b = inverse * F4(x, y, 1, 1)
        guard a.w != 0, b.w != 0 else { return nil }
        let near = F3(a.x, a.y, a.z) / a.w, far = F3(b.x, b.y, b.z) / b.w
        let span = far - near
        let length = simd_length(span)
        guard length > 0, length.isFinite else { return nil }
        return (near, span / length)
    }
}
