@testable import Loom3D
import LoomCore
import LoomModelPayload
import LoomSIMD
import XCTest

final class ModelRigTests: XCTestCase {
    private func character(_ spec: RigSpec) throws -> (AnimationPlayer3D, CharacterRig3D) {
        let player = AnimationPlayer3D(asset: try Model3DAsset(id: "rig", payload: DemoRig3D.payload()))
        let rig = CharacterRig3D(spec: spec)
        player.rig = rig
        return (player, rig)
    }

    private func node(at position: F3 = .zero, speed: Float? = nil) -> RigNode3D {
        var instance = M4(diagonal: F4(1, 1, 1, 1))
        instance.columns.3 = F4(position, 1)
        return RigNode3D(instance: instance, position: position, speed: speed)
    }

    private func trianglePlayer(
        positions: [Float] = [-1, -1, 0, 1, -1, 0, 1, 1, 0],
        joints: [ModelPreviewPayload.Joint], indices: [UInt16], weights: [Float],
        tracks: [ModelPreviewPayload.AnimationTrack], cards: [Float] = []
    ) throws -> AnimationPlayer3D {
        let mesh = ModelPreviewPayload.Mesh(
            positions: positions, normals: [], texcoords: [], indices: [0, 1, 2], material: -1,
            jointIndices: indices + indices + indices, jointWeights: weights + weights + weights, cards: cards
        )
        let asset = try Model3DAsset(id: "triangle", payload: .init(
            meshes: [mesh], materials: [], textures: [], skeleton: .init(joints: joints),
            animations: [.init(name: "move", duration: 1, tracks: tracks)]
        ))
        return AnimationPlayer3D(asset: asset)
    }

    private func trianglePositions(_ player: AnimationPlayer3D) -> [F3] {
        player.asset.submeshes[0].vertices.map { v in
            AnimationPlayer3D.skinPoint(
                F3(v.px, v.py, v.pz), normal: F3(0, 0, 1),
                joints: .init(v.j0, v.j1, v.j2, v.j3), weights: F4(v.w0, v.w1, v.w2, v.w3),
                skinMatrices: player.skinMatrices
            ).position
        }
    }

    func testSkinStartsInTheBindPoseBeforeAClipPlays() throws {
        var inverseBind = M3D.identity
        inverseBind.columns.3.x = -5
        let player = try trianglePlayer(
            positions: [4, -1, 0, 6, -1, 0, 6, 1, 0],
            joints: [
                .init(name: "root", parentIndex: -1, bindTranslation: F3(5, 0, 0)),
                .init(name: "part", parentIndex: 0, bindScale: .zero, inverseBindMatrix: inverseBind),
            ],
            indices: [1, 0, 0, 0], weights: [1, 0, 0, 0],
            tracks: [.init(jointIndex: 1, times: [0, 1], scales: [0, 0, 0, 1, 1, 1])]
        )
        XCTAssertEqual(trianglePositions(player), Array(repeating: F3(5, 0, 0), count: 3))
        let collapsed = try XCTUnwrap(player.asset.posedBounds(player.skinMatrices, hidden: []))
        XCTAssertEqual(collapsed.0, collapsed.1)
        player.play(clip: "move", loop: false, startTime: 1)
        player.evaluatePose()
        XCTAssertEqual(trianglePositions(player), [F3(4, -1, 0), F3(6, -1, 0), F3(6, 1, 0)])
    }

    func testAnimatedBoundsContainMixedSkinWeights() throws {
        let player = try trianglePlayer(
            joints: [.init(name: "base", parentIndex: -1), .init(name: "accent", parentIndex: 0)],
            indices: [0, 1, 0, 0], weights: [0.995, 0.005, 0, 0],
            tracks: [.init(jointIndex: 1, times: [0, 1], scales: [1, 1, 1, 500, -30, 2])]
        )
        player.play(clip: "move", loop: false)
        for t in [Float(0), 0.5, 1] {
            player.setTime(t)
            player.evaluatePose()
            for position in trianglePositions(player) {
                for axis in 0 ..< 3 {
                    XCTAssertGreaterThanOrEqual(position[axis] + 0.001, player.asset.lo[axis])
                    XCTAssertLessThanOrEqual(position[axis] - 0.001, player.asset.hi[axis])
                }
            }
        }
    }

    func testAnimatedBoundsContainAcceptedSkinWeightTotals() throws {
        for origin: Float in [-1000, 1000] {
            var inverseBind = M4(diagonal: F4(0.01, 0.01, 0.01, 1))
            inverseBind.columns.3.x = -origin / 100
            for weight: Float in [0.99, 1.01] {
                let player = try trianglePlayer(
                    positions: [origin - 1, -1, 0, origin + 1, -1, 0, origin + 1, 1, 0],
                    joints: [.init(name: "moving", parentIndex: -1, bindTranslation: F3(origin, 0, 0),
                                   bindScale: F3(repeating: 100), inverseBindMatrix: inverseBind)],
                    indices: [0, 0, 0, 0], weights: [weight, 0, 0, 0],
                    tracks: [.init(jointIndex: 0, times: [0, 1], translations: [origin, 0, 0, origin + 10, 0, 0])]
                )
                player.play(clip: "move", loop: false)
                for time: Float in [0, 1] {
                    player.setTime(time)
                    player.evaluatePose()
                    let points = trianglePositions(player)
                    XCTAssertEqual(points[1].x, (origin + 1 + 10 * time) * weight, accuracy: 0.001)
                    XCTAssertGreaterThanOrEqual(points[0].x + 0.001, player.asset.lo.x)
                    XCTAssertLessThanOrEqual(points[1].x - 0.001, player.asset.hi.x)
                }
            }
        }
        let mesh = ModelPreviewPayload.Mesh(
            positions: [-1, -1, 0, 1, -1, 0, 1, 1, 0], normals: [], texcoords: [], indices: [0, 1, 2], material: -1
        )
        let asset = try Model3DAsset(id: "static", payload: .init(meshes: [mesh], materials: [], textures: []))
        XCTAssertEqual(asset.lo, F3(-1, -1, 0))
        XCTAssertEqual(asset.hi, F3(1, 1, 0))
    }

    func testAnimatedBoundsKeepTheReachOfSkinnedCards() throws {
        let player = try trianglePlayer(
            joints: [.init(name: "moving", parentIndex: -1, bindScale: F3(repeating: 100),
                           inverseBindMatrix: M4(diagonal: F4(0.01, 0.01, 0.01, 1)))],
            indices: [0, 0, 0, 0], weights: [1, 0, 0, 0],
            tracks: [.init(jointIndex: 0, times: [0, 1], translations: [0, 0, 0, 100, 0, 0])],
            cards: [0, 0, 3, 4, 0, 0]
        )
        player.play(clip: "move", loop: false, startTime: 1)
        player.evaluatePose()
        let position = trianglePositions(player)[1]
        let packed = player.asset.submeshes[0].vertices[1].pad0
        let dx = Float(Int16(truncatingIfNeeded: packed)) / 1024
        let dy = Float(Int16(truncatingIfNeeded: packed >> 16)) / 1024
        XCTAssertEqual(position.x, 101, accuracy: 0.001)
        XCTAssertEqual(F3(dx, dy, 0), F3(3, 4, 0))
        let right = F3(0.6, -0.8, 0), up = F3(0.8, 0.6, 0)
        for scale in [F3(repeating: 1), F3(2, 0.25, 3), F3(2, 0, 1)] {
            let world = M3D.transformBounds(M4(diagonal: F4(scale, 1)), player.asset.lo, player.asset.hi)
            let corner = position * scale + (right * dx + up * dy) * abs(scale.x)
            XCTAssertLessThanOrEqual(corner.x, world.1.x)
        }
    }

    func testMaterialNamesDropTheirCopyNumber() {
        XCTAssertEqual(ModelMaterial3D.key("Skin.001"), "skin")
        XCTAssertEqual(ModelMaterial3D.key(" Leather.12 "), "leather")
        XCTAssertEqual(ModelMaterial3D.key("v1.5a"), "v1.5a")
        XCTAssertEqual(ModelMaterial3D.key("stone."), "stone.")
    }

    func testUploadReleasesTheVertices() throws {
        final class Upload: ModelUpload3D {}
        let mesh = try XCTUnwrap(Model3DAsset(id: "rig", payload: DemoRig3D.payload()).submeshes.first)
        XCTAssertFalse(mesh.vertices.isEmpty)
        mesh.upload = Upload()
        XCTAssertTrue(mesh.vertices.isEmpty && mesh.indices.isEmpty)
        XCTAssertGreaterThan(mesh.triangles, 0)
    }

    func testLocomotionPicksTheClipFromTheMeasuredSpeed() throws {
        func run(at speed: Float) throws -> AnimationPlayer3D {
            var spec = RigSpec()
            spec.locomotion = RigLocomotion(walk: "walk", run: "jog", idle: "idle")
            let (player, rig) = try character(spec)
            for frame in 0 ..< 120 {
                rig.step(node: node(at: F3(0, 0, Float(frame) / 60 * speed)), player: player, dt: 1 / 60, docClip: nil)
                player.advance(dt: 1 / 60)
            }
            XCTAssertEqual(rig.speed, speed, accuracy: 0.05)
            return player
        }
        XCTAssertEqual(try run(at: 0).clipName, "idle")
        let walk = try run(at: DemoRig3D.walkSpeed)
        XCTAssertEqual(walk.clipName, "walk")
        XCTAssertEqual(walk.speed, 1, accuracy: 0.05)
    }

    func testTransformsUndoThemselves() {
        let transform = M3D.trs(F3(1, 2, 3), F3(0, 90, 0), F3(2, 1, 1))
        let corner = transform * F4(0.5, 0.5, 0.5, 1)
        for (actual, expected) in zip([corner.x, corner.y, corner.z], [Float(1.5), 2.5, 2]) { XCTAssertEqual(actual, expected, accuracy: 1e-5) }
        let back = transform.inverse * corner
        for (actual, expected) in zip([back.x, back.y, back.z, back.w], [Float(0.5), 0.5, 0.5, 1]) { XCTAssertEqual(actual, expected, accuracy: 1e-5) }
    }
}
