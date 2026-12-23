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

    private func pose(_ player: AnimationPlayer3D, _ joint: String) throws -> M4 {
        let index = try XCTUnwrap(player.asset.skeleton?.jointIndex(named: joint))
        return player.globalPose[index]
    }

    private func height(_ player: AnimationPlayer3D, _ joint: String) throws -> Float { try pose(player, joint).columns.3.y }

    func testModelBuildsItsSkeletonClipsAndBounds() throws {
        let asset = try Model3DAsset(id: "rig", payload: DemoRig3D.payload())
        XCTAssertEqual(asset.skeleton?.joints.count, DemoRig3D.defs.count)
        XCTAssertEqual(asset.clips.map(\.name).sorted(), ["breathe", "idle", "jog", "walk"])
        XCTAssertEqual(asset.submeshes.count, 4)
        XCTAssertTrue(asset.submeshes.allSatisfy { $0.isSkinned && $0.triangles * 3 == $0.indices.count })
        XCTAssertThrowsError(try Model3DAsset(id: "broken", data: Data([1, 2, 3])))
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

    func testFeetStandOnTheGroundUnderEachOfThem() throws {
        var spec = RigSpec()
        spec.footIK = RigFootIK(feet: ["foot_L", "foot_R"])
        let (player, rig) = try character(spec)
        player.play(clip: "idle", speed: 0)
        rig.probe = { x, _, _, _ in .init(height: x > 0 ? 0.2 : 0, normal: F3(0, 1, 0)) }
        rig.step(node: node(speed: 0), player: player, dt: 0, docClip: "idle")
        XCTAssertEqual(try height(player, "foot_L"), 0.2 + DemoRig3D.ankleHeight, accuracy: 0.01)
        XCTAssertEqual(try height(player, "foot_R"), DemoRig3D.ankleHeight, accuracy: 0.01)
        let hip = try pose(player, "thigh_L").columns.3, knee = try pose(player, "shin_L").columns.3
        XCTAssertEqual(simd_length(knee - hip), simd_length(F3(0, 0.42, -0.01)), accuracy: 1e-3)
        XCTAssertGreaterThan(knee.z, 0.02)
    }

    func testHeadTurnsToTheTargetAndStopsAtItsLimit() throws {
        func yaw(_ target: F3) throws -> Float {
            var spec = RigSpec()
            spec.lookAt = RigLookAt(point: target, joints: ["head", "neck", "spine_3"], smoothing: 0)
            let (player, rig) = try character(spec)
            player.play(clip: "idle", speed: 0)
            rig.lookTarget = target
            rig.step(node: node(speed: 0), player: player, dt: 0, docClip: "idle")
            let forward = try pose(player, "head").columns.2
            return atan2(forward.x, forward.z) * 180 / .pi
        }
        XCTAssertEqual(try yaw(F3(1.73, 1.65, 3)), 30, accuracy: 2)
        XCTAssertEqual(try yaw(F3(5, 1.65, 0.01)), 70, accuracy: 2)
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

    func testSpringChainKeepsItsBoneLengths() throws {
        var spec = RigSpec()
        spec.springs = [RigSpring(joints: (1 ... 5).map { "scarf_\($0)" }, wind: F3(4, 0, 1))]
        let (player, rig) = try character(spec)
        player.play(clip: "idle")
        for frame in 0 ..< 90 {
            rig.step(node: node(at: F3(sin(Float(frame) / 9), 0, 0)), player: player, dt: 1 / 60, docClip: "idle")
            for link in 1 ..< 5 {
                let a = try pose(player, "scarf_\(link)").columns.3, b = try pose(player, "scarf_\(link + 1)").columns.3
                let bound = DemoRig3D.defs[DemoRig3D.index("scarf_\(link + 1)")].at - DemoRig3D.defs[DemoRig3D.index("scarf_\(link)")].at
                XCTAssertEqual(simd_length(b - a), simd_length(bound), accuracy: 1e-3)
            }
        }
    }

    func testTransformsUndoThemselves() {
        let transform = M3D.trs(F3(1, 2, 3), F3(0, 90, 0), F3(2, 1, 1))
        let corner = transform * F4(0.5, 0.5, 0.5, 1)
        for (actual, expected) in zip([corner.x, corner.y, corner.z], [Float(1.5), 2.5, 2]) { XCTAssertEqual(actual, expected, accuracy: 1e-5) }
        let back = transform.inverse * corner
        for (actual, expected) in zip([back.x, back.y, back.z, back.w], [Float(0.5), 0.5, 0.5, 1]) { XCTAssertEqual(actual, expected, accuracy: 1e-5) }
    }
}
