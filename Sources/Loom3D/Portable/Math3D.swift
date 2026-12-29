import CLoomBridge
import Foundation
import LoomSIMD

public typealias F3 = SIMD3<Float>
public typealias F4 = SIMD4<Float>
public typealias M4 = simd_float4x4

enum M3D {
    static let identity = matrix_identity_float4x4

    static func perspective(fovY: Float, aspect: Float, near: Float, far: Float) -> M4 {
        loom_scene_perspective(fovY, aspect, near, far).matrix
    }

    static func ortho(halfWidth w: Float, halfHeight h: Float, near: Float, far: Float) -> M4 {
        loom_scene_ortho(w, h, near, far).matrix
    }

    static func lookAt(eye: F3, target: F3, up: F3 = F3(0, 1, 0)) -> M4 {
        loom_scene_look_at(.init(eye), .init(target), .init(up)).matrix
    }

    @inline(__always)
    static func trs(_ t: F3, _ degrees: F3, _ s: F3) -> M4 {
        if (degrees.x.bitPattern | degrees.y.bitPattern | degrees.z.bitPattern) == 0 {
            let c0 = F3(1, 0, -0.0) * s.x
            let c1 = F3(0, 1, 0) * s.y
            let c2 = F3(0, 0, 1) * s.z
            return M4(columns: (F4(c0, 0), F4(c1, 0), F4(c2, 0), F4(t, 1)))
        }
        let r = degrees * (Float.pi / 180)
        let cx = cos(r.x), sx = sin(r.x), cy = cos(r.y), sy = sin(r.y), cz = cos(r.z), sz = sin(r.z)
        let c0 = F3(cy * cz, cy * sz, -sy)
        let c1 = F3(sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy)
        let c2 = F3(cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cx * cy)
        return M4(columns: (F4(c0 * s.x, 0), F4(c1 * s.y, 0), F4(c2 * s.z, 0), F4(t, 1)))
    }

    @inline(__always)
    static func tqs(_ t: F3, _ q: simd_quatf, _ s: F3) -> M4 {
        let r = simd_float3x3(q)
        return M4(columns: (F4(r.columns.0 * s.x, 0), F4(r.columns.1 * s.y, 0), F4(r.columns.2 * s.z, 0), F4(t, 1)))
    }

    @inline(__always)
    static func transformBounds(_ m: M4, _ lo: F3, _ hi: F3) -> (F3, F3) {
        let c = (lo + hi) * 0.5, e = (hi - lo) * 0.5
        let wc = (m * F4(c, 1))
        let a0 = simd_abs(F3(m.columns.0.x, m.columns.0.y, m.columns.0.z))
        let a1 = simd_abs(F3(m.columns.1.x, m.columns.1.y, m.columns.1.z))
        let a2 = simd_abs(F3(m.columns.2.x, m.columns.2.y, m.columns.2.z))
        let we = a0 * e.x + a1 * e.y + a2 * e.z
        let center = F3(wc.x, wc.y, wc.z)
        return (center - we, center + we)
    }

    static func frustumPlanes(_ m: M4) -> [F4] {
        loom_scene_planes(.init(m)).vectors
    }

    @inline(__always)
    static func boxVisible(_ planes: [F4], _ lo: F3, _ hi: F3, margin: Float) -> Bool {
        let c = (lo + hi) * 0.5, e = (hi - lo) * 0.5
        for i in 0..<6 {
            let p = planes[i]
            let n = F3(p.x, p.y, p.z)
            let d = simd_dot(n, c) + p.w
            let r = simd_dot(simd_abs(n), e)
            if d + r < -margin { return false }
        }
        return true
    }

    static func rayBox(_ o: F3, _ d: F3, _ lo: F3, _ hi: F3) -> Float? {
        let distance = loom_scene_box_ray(.init(o), .init(d), .init(lo), .init(hi))
        return distance >= 0 ? distance : nil
    }
}

extension Float {
    func clamped(_ r: ClosedRange<Float>) -> Float { Swift.min(Swift.max(self, r.lowerBound), r.upperBound) }
}

extension LoomRigMatrix {
    var matrix: M4 { M4(columns: (columns.0.vector, columns.1.vector, columns.2.vector, columns.3.vector)) }
}

extension LoomViewPlanes {
    var vectors: [F4] {
        [planes.0.vector, planes.1.vector, planes.2.vector, planes.3.vector, planes.4.vector, planes.5.vector]
    }
}
