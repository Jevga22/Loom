import Foundation
import LoomSIMD
import LoomModelPayload

public enum DemoRig3D {
    public static let walkSpeed: Float = 1.2
    public static let jogSpeed: Float = 2.8
    public static let walkDuration: Float = 0.9
    public static let jogDuration: Float = 0.6
    public static let ankleHeight: Float = 0.08

    static let defs: [(name: String, parent: Int, at: F3)] = [
        ("root", -1, F3(0, 0, 0)),
        ("hips", 0, F3(0, 0.95, 0)),
        ("spine_1", 1, F3(0, 1.08, 0)),
        ("spine_2", 2, F3(0, 1.22, 0)),
        ("spine_3", 3, F3(0, 1.36, 0)),
        ("neck", 4, F3(0, 1.5, 0)),
        ("head", 5, F3(0, 1.6, 0)),
        ("upperarm_L", 4, F3(0.2, 1.45, 0)),
        ("forearm_L", 7, F3(0.22, 1.17, 0)),
        ("hand_L", 8, F3(0.23, 0.92, 0)),
        ("upperarm_R", 4, F3(-0.2, 1.45, 0)),
        ("forearm_R", 10, F3(-0.22, 1.17, 0)),
        ("hand_R", 11, F3(-0.23, 0.92, 0)),
        ("thigh_L", 1, F3(0.1, 0.92, 0)),
        ("shin_L", 13, F3(0.1, 0.5, 0.01)),
        ("foot_L", 14, F3(0.1, 0.08, 0)),
        ("toe_L", 15, F3(0.1, 0.02, 0.13)),
        ("thigh_R", 1, F3(-0.1, 0.92, 0)),
        ("shin_R", 17, F3(-0.1, 0.5, 0.01)),
        ("foot_R", 18, F3(-0.1, 0.08, 0)),
        ("toe_R", 19, F3(-0.1, 0.02, 0.13)),
        ("scarf_1", 5, F3(0, 1.46, -0.1)),
        ("scarf_2", 21, F3(0, 1.34, -0.13)),
        ("scarf_3", 22, F3(0, 1.22, -0.15)),
        ("scarf_4", 23, F3(0, 1.1, -0.16)),
        ("scarf_5", 24, F3(0, 0.98, -0.17)),
    ]

    static func index(_ name: String) -> Int { defs.firstIndex { $0.name == name } ?? 0 }

    public static func payload() -> ModelPreviewPayload {
        var joints: [ModelPreviewPayload.Joint] = []
        for d in defs {
            let local = d.parent >= 0 ? d.at - defs[d.parent].at : d.at
            var inverse = matrix_identity_float4x4
            inverse.columns.3 = SIMD4<Float>(-d.at.x, -d.at.y, -d.at.z, 1)
            joints.append(.init(name: d.name, parentIndex: Int32(d.parent), bindTranslation: local, bindRotation: SIMD4(0, 0, 0, 1), bindScale: F3(1, 1, 1), inverseBindMatrix: inverse))
        }
        let colors: [SIMD4<Float>] = [SIMD4(0.78, 0.68, 0.52, 1), SIMD4(0.26, 0.32, 0.44, 1), SIMD4(0.93, 0.77, 0.62, 1), SIMD4(0.86, 0.22, 0.2, 1)]
        let parts: [(String, F3, F3, Int)] = [
            ("hips", F3(0, 0.92, 0), F3(0.3, 0.16, 0.2), 1),
            ("spine_1", F3(0, 1.15, 0), F3(0.32, 0.16, 0.2), 0),
            ("spine_2", F3(0, 1.29, 0), F3(0.34, 0.16, 0.21), 0),
            ("spine_3", F3(0, 1.42, 0), F3(0.36, 0.14, 0.21), 0),
            ("neck", F3(0, 1.54, 0), F3(0.1, 0.08, 0.1), 2),
            ("head", F3(0, 1.72, 0.01), F3(0.26, 0.26, 0.26), 2),
            ("upperarm_L", F3(0.21, 1.31, 0), F3(0.09, 0.28, 0.09), 0),
            ("forearm_L", F3(0.225, 1.05, 0), F3(0.08, 0.25, 0.08), 2),
            ("upperarm_R", F3(-0.21, 1.31, 0), F3(0.09, 0.28, 0.09), 0),
            ("forearm_R", F3(-0.225, 1.05, 0), F3(0.08, 0.25, 0.08), 2),
            ("thigh_L", F3(0.1, 0.71, 0), F3(0.13, 0.42, 0.14), 1),
            ("shin_L", F3(0.1, 0.29, 0), F3(0.11, 0.42, 0.12), 1),
            ("foot_L", F3(0.1, 0.04, 0.05), F3(0.11, 0.08, 0.22), 3),
            ("thigh_R", F3(-0.1, 0.71, 0), F3(0.13, 0.42, 0.14), 1),
            ("shin_R", F3(-0.1, 0.29, 0), F3(0.11, 0.42, 0.12), 1),
            ("foot_R", F3(-0.1, 0.04, 0.05), F3(0.11, 0.08, 0.22), 3),
            ("scarf_1", F3(0, 1.4, -0.115), F3(0.14, 0.12, 0.03), 3),
            ("scarf_2", F3(0, 1.28, -0.14), F3(0.13, 0.12, 0.03), 3),
            ("scarf_3", F3(0, 1.16, -0.155), F3(0.12, 0.12, 0.03), 3),
            ("scarf_4", F3(0, 1.04, -0.165), F3(0.11, 0.12, 0.03), 3),
        ]
        var meshes: [ModelPreviewPayload.Mesh] = []
        for material in 0 ..< colors.count {
            var positions: [Float] = [], normals: [Float] = [], uvs: [Float] = [], indices: [UInt32] = []
            var jointIndices: [UInt16] = [], weights: [Float] = []
            for part in parts where part.3 == material {
                let bone = UInt16(index(part.0))
                let h = part.2 * 0.5
                let faces: [(F3, [F3])] = [
                    (F3(0, 0, 1), [F3(-h.x, -h.y, h.z), F3(h.x, -h.y, h.z), F3(h.x, h.y, h.z), F3(-h.x, h.y, h.z)]),
                    (F3(0, 0, -1), [F3(h.x, -h.y, -h.z), F3(-h.x, -h.y, -h.z), F3(-h.x, h.y, -h.z), F3(h.x, h.y, -h.z)]),
                    (F3(1, 0, 0), [F3(h.x, -h.y, h.z), F3(h.x, -h.y, -h.z), F3(h.x, h.y, -h.z), F3(h.x, h.y, h.z)]),
                    (F3(-1, 0, 0), [F3(-h.x, -h.y, -h.z), F3(-h.x, -h.y, h.z), F3(-h.x, h.y, h.z), F3(-h.x, h.y, -h.z)]),
                    (F3(0, 1, 0), [F3(-h.x, h.y, h.z), F3(h.x, h.y, h.z), F3(h.x, h.y, -h.z), F3(-h.x, h.y, -h.z)]),
                    (F3(0, -1, 0), [F3(-h.x, -h.y, -h.z), F3(h.x, -h.y, -h.z), F3(h.x, -h.y, h.z), F3(-h.x, -h.y, h.z)]),
                ]
                for (n, corners) in faces {
                    let base = UInt32(positions.count / 3)
                    for c in corners {
                        let p = part.1 + c
                        positions += [p.x, p.y, p.z]
                        normals += [n.x, n.y, n.z]
                        uvs += [0, 0]
                        jointIndices += [bone, 0, 0, 0]
                        weights += [1, 0, 0, 0]
                    }
                    indices += [base, base + 1, base + 2, base, base + 2, base + 3]
                }
            }
            meshes.append(.init(positions: positions, normals: normals, texcoords: uvs, indices: indices, material: Int32(material), jointIndices: jointIndices, jointWeights: weights))
        }
        let materials = colors.map { ModelPreviewPayload.Material(color: $0, metalness: 0, roughness: 0.7, texture: -1, lighting: .physicallyBased, isDoubleSided: false) }
        let clips = [
            gait(name: "walk", duration: walkDuration, speed: walkSpeed, stance: 0.6, drop: 0.09, lift: 0.11, arms: 22),
            gait(name: "jog", duration: jogDuration, speed: jogSpeed, stance: 0.4, drop: 0.11, lift: 0.16, arms: 38),
            idle(),
            breathe(),
        ]
        return ModelPreviewPayload(meshes: meshes, materials: materials, textures: [], skeleton: .init(joints: joints), animations: clips)
    }

    public static func register(named name: String = "rig.glb") {
        ModelLibrary.register(name: name, payload: payload())
    }

    static func pitch(_ degrees: Float) -> simd_quatf { simd_quatf(angle: degrees * .pi / 180, axis: F3(1, 0, 0)) }

    struct Pose {
        var translations: [F3]
        var rotations: [simd_quatf]
        init() {
            translations = defs.map { $0.parent >= 0 ? $0.at - defs[$0.parent].at : $0.at }
            rotations = Array(repeating: simd_quatf(ix: 0, iy: 0, iz: 0, r: 1), count: defs.count)
        }
    }

    static func legPose(_ pose: inout Pose, side: String, hips: F3, ankle: F3) {
        let thigh = index("thigh_\(side)"), shin = index("shin_\(side)"), foot = index("foot_\(side)")
        let hipAt = hips + (defs[thigh].at - defs[index("hips")].at)
        let l1 = simd_length(defs[shin].at - defs[thigh].at), l2 = simd_length(defs[foot].at - defs[shin].at)
        let toAnkle = ankle - hipAt
        let d = max(0.05, min(simd_length(toAnkle), l1 + l2 - 0.002))
        let phi = atan2(toAnkle.z, -toAnkle.y)
        let alpha = acos(max(-1, min(1, (l1 * l1 + d * d - l2 * l2) / (2 * l1 * d))))
        let thighDirection = F3(0, -cos(phi + alpha), sin(phi + alpha))
        let knee = hipAt + thighDirection * l1
        let shinDirection = simd_normalize(hipAt + simd_normalize(toAnkle) * d - knee)
        let thighBind = simd_normalize(defs[shin].at - defs[thigh].at)
        let shinBind = simd_normalize(defs[foot].at - defs[shin].at)
        let thighGlobal = RigMath.fromTo(thighBind, thighDirection)
        let shinGlobal = RigMath.fromTo(shinBind, shinDirection)
        pose.rotations[thigh] = thighGlobal
        pose.rotations[shin] = simd_normalize(thighGlobal.inverse * shinGlobal)
        pose.rotations[foot] = simd_normalize(shinGlobal.inverse)
    }

    static func gait(name: String, duration: Float, speed: Float, stance: Float, drop: Float, lift: Float, arms: Float) -> ModelPreviewPayload.AnimationClip {
        let stride = speed * duration * stance
        return clip(name: name, duration: duration, steps: 36) { u in
            var pose = Pose()
            let hipsAt = defs[index("hips")].at - F3(0, drop, 0)
            pose.translations[index("hips")] = hipsAt
            for (side, offset) in [("L", Float(0)), ("R", Float(0.5))] {
                let p = (u + offset).truncatingRemainder(dividingBy: 1)
                let x = side == "L" ? Float(0.1) : -0.1
                var z: Float, y = ankleHeight
                if p < stance {
                    z = stride / 2 - stride * (p / stance)
                } else {
                    let s = (p - stance) / (1 - stance)
                    let e = s * s * (3 - 2 * s)
                    z = -stride / 2 + stride * e
                    y += lift * sin(.pi * s)
                }
                legPose(&pose, side: side, hips: hipsAt, ankle: F3(x, y, z))
                let swing = cos(2 * .pi * p) * arms
                pose.rotations[index(side == "L" ? "upperarm_R" : "upperarm_L")] = pitch(-swing)
            }
            pose.rotations[index("spine_1")] = pitch(3 + 2 * sin(4 * .pi * u))
            return pose
        }
    }

    static func idle() -> ModelPreviewPayload.AnimationClip {
        clip(name: "idle", duration: 2.5, steps: 20) { u in
            var pose = Pose()
            let hipsAt = defs[index("hips")].at - F3(0, 0.03 + 0.005 * sin(2 * .pi * u), 0)
            pose.translations[index("hips")] = hipsAt
            legPose(&pose, side: "L", hips: hipsAt, ankle: F3(0.1, ankleHeight, 0))
            legPose(&pose, side: "R", hips: hipsAt, ankle: F3(-0.1, ankleHeight, 0))
            pose.rotations[index("spine_2")] = pitch(1.5 * sin(2 * .pi * u))
            pose.rotations[index("upperarm_L")] = simd_quatf(angle: 0.06, axis: F3(0, 0, 1))
            pose.rotations[index("upperarm_R")] = simd_quatf(angle: -0.06, axis: F3(0, 0, 1))
            return pose
        }
    }

    static func breathe() -> ModelPreviewPayload.AnimationClip {
        clip(name: "breathe", duration: 3, steps: 12) { u in
            var pose = Pose()
            pose.rotations[index("spine_3")] = pitch(-4 * sin(.pi * u) * sin(.pi * u))
            pose.rotations[index("head")] = pitch(3 * sin(.pi * u) * sin(.pi * u))
            return pose
        }
    }

    static func clip(name: String, duration: Float, steps: Int, pose: (Float) -> Pose) -> ModelPreviewPayload.AnimationClip {
        var times: [Float] = []
        var poses: [Pose] = []
        for s in 0 ... steps {
            let u = Float(s) / Float(steps)
            times.append(u * duration)
            poses.append(pose(u.truncatingRemainder(dividingBy: 1)))
        }
        var tracks: [ModelPreviewPayload.AnimationTrack] = []
        for j in 0 ..< defs.count {
            var t: [Float] = [], r: [Float] = []
            for p in poses {
                let v = p.translations[j], q = p.rotations[j].vector
                t += [v.x, v.y, v.z]
                r += [q.x, q.y, q.z, q.w]
            }
            tracks.append(.init(jointIndex: UInt32(j), times: times, translations: t, rotations: r))
        }
        return .init(name: name, duration: duration, tracks: tracks)
    }
}
