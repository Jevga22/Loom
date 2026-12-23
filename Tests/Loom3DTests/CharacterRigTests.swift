import XCTest
import AppKit
import Metal
import simd
@testable import Loom3D
@testable import LoomUI
import LoomCompiler
import LoomCore

final class CharacterRigTests: XCTestCase {
    override func setUp() {
        Loom3D.install()
        DemoRig3D.register(named: "rig.glb")
    }

    func view(_ body: String, states: String = "") throws -> (LoomView, LoomScenePlugin) {
        let source = """
        \(states)
        Scene3D(camera: .perspective(fov: 40, position: [0, 2, 6], target: [0, 1, 0]), shadows: false) {
        \(body)
        }.frame(width: 400, height: 300)
        """
        let doc = try LoomCompiler.compile(source)
        let v = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 400, height: 300), trust: .app)
        v.startSources()
        v.updateNow()
        let p = try XCTUnwrap(v.plugin(LoomScenePlugin.self))
        p.scene.update()
        return (v, p)
    }

    func joint(_ p: LoomScenePlugin, _ name: String, node: String = "hero") throws -> F3 {
        let n = try XCTUnwrap(p.scene.node(node))
        n.ensurePoseEvaluated()
        return try XCTUnwrap(n.jointWorldPosition(named: name))
    }

    func forward(_ p: LoomScenePlugin, _ name: String, node: String = "hero") throws -> F3 {
        let n = try XCTUnwrap(p.scene.node(node))
        n.ensurePoseEvaluated()
        let m = try XCTUnwrap(n.jointWorldMatrix(named: name))
        return simd_normalize(F3(m.columns.2.x, m.columns.2.y, m.columns.2.z))
    }

    func testFootIKPlantsEachFootOnTheGroundUnderIt() throws {
        let (_, p) = try view("""
            Mesh(.box).size([10, 0.2, 10]).position([0, -0.1, 0])
            Mesh(.box).size([0.5, 0.2, 1]).position([0.25, 0.1, 0])
            Model("rig.glb").play("idle").speed(0).footIK(["foot_L", "foot_R"]).id("hero")
        """)
        let left = try joint(p, "foot_L"), right = try joint(p, "foot_R")
        XCTAssertEqual(left.y, 0.2 + DemoRig3D.ankleHeight, accuracy: 0.01, "the left foot stands on the 0.2 step")
        XCTAssertEqual(right.y, DemoRig3D.ankleHeight, accuracy: 0.01, "the right foot stays on the floor")
        XCTAssertEqual(left.x, 0.1, accuracy: 0.02)
        let knee = try joint(p, "shin_L")
        XCTAssertGreaterThan(knee.z, 0.02, "the raised leg bends its knee forwards")
        let hip = try joint(p, "thigh_L")
        let thigh = simd_length(F3(0.1, 0.5, 0.01) - F3(0.1, 0.92, 0)), shin = simd_length(F3(0.1, 0.08, 0) - F3(0.1, 0.5, 0.01))
        XCTAssertEqual(simd_length(knee - hip), thigh, accuracy: 1e-3, "IK keeps bone lengths")
        XCTAssertEqual(simd_length(left - knee), shin, accuracy: 1e-3)
    }

    func testFootIKDropsThePelvisToLowerGroundAndRespectsItsLimit() throws {
        let (_, low) = try view("""
            Mesh(.box).size([10, 0.2, 10]).position([0, -0.25, 0])
            Model("rig.glb").play("idle").speed(0).footIK(["foot_L", "foot_R"]).id("hero")
        """)
        XCTAssertEqual(try joint(low, "foot_L").y, DemoRig3D.ankleHeight - 0.15, accuracy: 0.01)
        XCTAssertEqual(try joint(low, "hips").y, 0.95 - 0.03 - 0.15, accuracy: 0.02, "the hips follow the lower ground")
        let (_, high) = try view("""
            Mesh(.box).size([10, 0.2, 10]).position([0, -0.1, 0])
            Mesh(.box).size([0.5, 2, 1]).position([0.25, 0, 0])
            Model("rig.glb").play("idle").speed(0).footIK(feet: ["foot_L", "foot_R"], maxStep: 0.3).id("hero")
        """)
        let left = try joint(high, "foot_L")
        XCTAssertLessThanOrEqual(left.y, 0.3 + DemoRig3D.ankleHeight + 0.01, "a step higher than maxStep is clamped")
        XCTAssertTrue(left.x.isFinite && left.y.isFinite && left.z.isFinite)
    }

    func testFootIKAlignsTheFootToASlope() throws {
        let (_, p) = try view("""
            Mesh(.box).size([4, 0.2, 4]).position([0, -0.1, 0]).rotation([-15, 0, 0])
            Model("rig.glb").play("idle").speed(0).footIK(["foot_L", "foot_R"]).id("hero")
        """)
        let toe = try forward(p, "foot_L")
        XCTAssertEqual(asin(toe.y) * 180 / .pi, 15, accuracy: 3, "the foot pitches with the 15° slope")
    }

    func testLookAtTurnsTheHeadWithinItsLimits() throws {
        func yaw(_ target: String) throws -> Float {
            let (_, p) = try view("""
                Model("rig.glb").play("idle").speed(0).lookAt(target: \(target), joints: ["head", "neck", "spine_3"], smoothing: 0).id("hero")
            """)
            let f = try forward(p, "head")
            return atan2(f.x, f.z) * 180 / .pi
        }
        XCTAssertEqual(try yaw("[1.73, 1.65, 3]"), 30, accuracy: 2, "a target 30° to the left")
        XCTAssertEqual(try yaw("[5, 1.65, 0.01]"), 70, accuracy: 2, "a target at 90° stops at the 70° limit")
        XCTAssertEqual(abs(try yaw("[0.3, 1.65, -5]")), 0, accuracy: 5, "a target behind fades the look out")
        let (_, p) = try view("""
            Model("rig.glb").play("idle").speed(0).lookAt(target: [0, 4, 2], joints: ["head", "neck"], limits: [60, 20], smoothing: 0).id("hero")
        """)
        let up = try forward(p, "head")
        XCTAssertEqual(asin(up.y) * 180 / .pi, 20, accuracy: 2, "pitch stops at its limit")
    }

    func testLookAtFollowsANodeWithSmoothing() throws {
        let (_, p) = try view("""
            Model("rig.glb").play("idle").speed(0).lookAt(target: "ball", smoothing: 0.2).id("hero")
            Mesh(.sphere).size(0.2).position([3, 1.6, 3]).id("ball")
        """)
        var last: Float = -1
        for _ in 0 ..< 30 {
            p.tick(1 / 60)
            let f = try forward(p, "head")
            let yaw = atan2(f.x, f.z)
            XCTAssertGreaterThanOrEqual(yaw, last - 1e-4, "the head eases towards the target without overshoot")
            last = yaw
        }
        XCTAssertEqual(last * 180 / .pi, 45, accuracy: 4)
    }

    func scarf(_ p: LoomScenePlugin) throws -> [F3] {
        try (1 ... 5).map { try joint(p, "scarf_\($0)") }
    }

    func testSpringBonesStayBoundedAndDeterministic() throws {
        func run(_ steps: [Double]) throws -> [F3] {
            let (v, p) = try view("""
                Model("rig.glb").position([x, 0, 0]).play("idle").springBones(["scarf_1", "scarf_2", "scarf_3", "scarf_4", "scarf_5"], stiffness: 0.5, damping: 0.15, wind: [4, 0, 1]).id("hero")
            """, states: "state x = 0.0")
            var x = 0.0
            for (i, dt) in steps.enumerated() {
                x += i % 90 < 45 ? 3 * dt : -3 * dt
                v.runtime.set("x", .double(x))
                v.updateNow()
                p.tick(dt)
                let points = try scarf(p)
                for k in 0 ..< 4 {
                    let length = simd_length(points[k + 1] - points[k])
                    XCTAssertEqual(length, 0.12, accuracy: 0.02, "segment \(k) keeps its length")
                    XCTAssertTrue(points[k].x.isFinite && points[k].y.isFinite && points[k].z.isFinite)
                }
                XCTAssertLessThan(simd_length(points[4] - points[0]), 0.5)
            }
            return try scarf(p)
        }
        let mixed = (0 ..< 400).map { i -> Double in [1.0 / 30, 1.0 / 60, 1.0 / 120, 1.0 / 144][i % 4] }
        let a = try run(mixed)
        let b = try run(mixed)
        XCTAssertEqual(a, b, "the same frame times give the same scarf")
        _ = try run(Array(repeating: 1.0 / 20, count: 200))
    }

    func testSpringBonesTrailBehindMotionAndSway() throws {
        let (v, p) = try view("""
            Model("rig.glb").position([0, 0, z]).play("idle").springBones(["scarf_1", "scarf_2", "scarf_3", "scarf_4", "scarf_5"]).id("hero")
        """, states: "state z = 0.0")
        p.tick(1 / 60)
        let rest = try scarf(p)
        var z = 0.0
        for _ in 0 ..< 20 {
            z += 3.0 / 60
            v.runtime.set("z", .double(z))
            v.updateNow()
            p.tick(1 / 60)
        }
        let moving = try scarf(p)
        let restLag = rest[4].z - rest[0].z, movingLag = moving[4].z - moving[0].z
        XCTAssertLessThan(movingLag, restLag - 0.02, "running forwards swings the scarf back")
    }

    func testLocomotionMatchesStrideSoStanceFeetDontSlide() throws {
        for speed in [1.2, 2.0, 2.8] {
            let (_, p) = try view("""
                Model("rig.glb").move([0, 0, \(speed)]).play("idle").locomotion(walk: "walk", run: "jog", idle: "idle", speeds: [1.2, 2.8]).id("hero")
            """)
            var plantedAt: F3?
            var worst: Float = 0
            var plants = 0
            for frame in 0 ..< 240 {
                p.tick(1 / 60)
                guard frame > 60 else { continue }
                let foot = try joint(p, "foot_L")
                if foot.y < DemoRig3D.ankleHeight + 0.004 {
                    if let start = plantedAt {
                        worst = max(worst, simd_length(F2(foot.x - start.x, foot.z - start.z)))
                    } else {
                        plantedAt = foot
                        plants += 1
                    }
                } else {
                    plantedAt = nil
                }
            }
            XCTAssertGreaterThan(plants, 1, "the left foot plants repeatedly at \(speed) m/s")
            XCTAssertLessThan(worst, speed < 1.5 || speed > 2.7 ? 0.02 : 0.06, "a planted foot stays put at \(speed) m/s")
        }
    }

    func testResumingAStoppedClipContinuesWhereItPaused() throws {
        let (v, p) = try view("""
            Model("rig.glb").play("idle").stop(paused).id("hero")
        """, states: "state paused = false")
        for _ in 0 ..< 30 { p.tick(1 / 60) }
        let player = try XCTUnwrap(p.scene.node("hero")?.animPlayer)
        let played = player.time
        XCTAssertGreaterThan(played, 0.2)
        for paused in [true, false] {
            v.runtime.set("paused", .bool(paused))
            v.updateNow()
            p.scene.update()
            XCTAssertEqual(player.playing, !paused)
            XCTAssertEqual(player.time, played, accuracy: 1e-5)
        }
    }

    func testLocomotionGoesIdleFacesMotionAndFiresFootsteps() throws {
        let (v, p) = try view("""
            Model("rig.glb").position([x, 0, 0]).play("idle").locomotion(walk: "walk", idle: "idle", face: true).footIK(["foot_L", "foot_R"]).id("hero")
            Mesh(.box).size([40, 0.2, 40]).position([0, -0.1, 0])
        """, states: """
        state x = 0.0
        state steps = 0
        on animationEvent(name, id, foot) { if name == "footstep" { steps += 1 } }
        """)
        var x = 0.0
        for _ in 0 ..< 150 {
            x += 1.2 / 60
            v.runtime.set("x", .double(x))
            v.updateNow()
            p.tick(1 / 60)
        }
        let n = try XCTUnwrap(p.scene.node("hero"))
        XCTAssertEqual(n.animPlayer?.clipName, "walk")
        let f = try forward(p, "head")
        XCTAssertGreaterThan(f.x, 0.85, "face: true turns the body towards +x, where it walks")
        XCTAssertGreaterThanOrEqual(Int(v.runtime.value(of: "steps")?.asDouble ?? 0), 3, "footsteps reach the document")
        for _ in 0 ..< 90 { p.tick(1 / 60) }
        XCTAssertEqual(n.animPlayer?.clipName, "idle", "standing still goes back to idle")
    }

    func testChangingThePlaySpeedKeepsTheClipRunning() throws {
        let (v, p) = try view("""
            Model("rig.glb").play("idle", speed: pace).id("hero")
        """, states: "state pace = 1.0")
        for _ in 0 ..< 30 { p.tick(1 / 60) }
        let player = try XCTUnwrap(p.scene.node("hero")?.animPlayer)
        let played = player.time
        XCTAssertGreaterThan(played, 0.2)
        v.runtime.set("pace", .double(2))
        v.updateNow()
        p.scene.update()
        XCTAssertEqual(player.speed, 2)
        XCTAssertEqual(player.time, played, accuracy: 1e-5, "a new speed does not rewind the clip")
    }

    func testAdditiveLayerAddsMotionOnTopOfAnyClip() throws {
        let (v, p) = try view("""
            Model("rig.glb").play("idle").speed(0).mix("breathe", weight: w, additive: true).id("hero")
        """, states: "state w = 0.0")
        let base = try forward(p, "head")
        for _ in 0 ..< 90 { p.tick(1 / 60) }
        XCTAssertEqual(try forward(p, "head"), base, "weight 0 adds nothing")
        v.runtime.set("w", .double(1))
        v.updateNow()
        for _ in 0 ..< 90 { p.tick(1 / 60) }
        let breathing = try forward(p, "head")
        XCTAssertGreaterThan(simd_length(breathing - base), 0.01, "the breathe clip bends the spine and head on top of idle")
        XCTAssertEqual(p.scene.node("hero")?.animPlayer?.clipName, "idle")
    }

    func testEightSpringChainsPerModel() throws {
        let joints = ["scarf_1", "scarf_2", "scarf_3", "scarf_4", "scarf_5", "head", "neck", "spine_3", "foot_L"]
        func chains(_ n: Int) -> String { (0..<n).map { ".springBones([\"\(joints[$0])\", \"\(joints[$0 + 1])\"], stiffness: \(Double($0 + 1) / 10))" }.joined() }
        let (_, p) = try view("Model(\"rig.glb\").play(\"idle\")\(chains(8)).id(\"hero\")")
        let spec = try XCTUnwrap(p.scene.node("hero")?.rig?.spec)
        XCTAssertEqual(spec.springs.count, 8, "hair, cloak, two scarf ends, obi and a cape all keep their chains")
        XCTAssertEqual(spec.springs.last?.joints, [joints[7], joints[8]])
        XCTAssertEqual(Double(spec.springs.last?.stiffness ?? 0), 0.8, accuracy: 1e-6)
        XCTAssertThrowsError(try LoomCompiler.compile("Scene3D { Model(\"rig.glb\")\(chains(8)).springBones([\"a\", \"b\"]) }")) {
            XCTAssertTrue("\($0)".contains("at most 8 .springBones chains per model, got 9"), "\($0)")
        }
    }

    func testRigOptionsCompileAndClamp() throws {
        let (_, p) = try view("""
            Model("rig.glb").footIK(feet: ["foot_L"], weight: 5, maxStep: 99).lookAt(target: "a", limits: [400, -5]).springBones(["a", "b"], damping: 3, gravity: [0, -100, 0]).locomotion(walk: "walk", speeds: [-1, 0])
        """)
        let scene = p.scene
        let spec = try XCTUnwrap(scene.nodes.first { $0.kind == .model }?.rig?.spec)
        XCTAssertEqual(spec.footIK?.weight, 1)
        XCTAssertEqual(spec.footIK?.maxStep, 5)
        XCTAssertEqual(spec.lookAt?.limits, SIMD2(179, 0))
        XCTAssertEqual(spec.springs.first?.damping, 1)
        XCTAssertEqual(spec.springs.first?.gravity, F3(0, -50, 0))
        XCTAssertEqual(spec.locomotion?.speeds.x, 0.05)
        XCTAssertGreaterThan(spec.locomotion?.speeds.y ?? 0, spec.locomotion?.speeds.x ?? 0)
        for (source, message) in [
            ("Scene3D { Model(\"rig.glb\").footIK(weight: 1) }", "needs the foot joints"),
            ("Scene3D { Model(\"rig.glb\").lookAt(joints: [\"head\"]) }", "needs a target"),
            ("Scene3D { Model(\"rig.glb\").springBones(stiffness: 1) }", "needs a joint chain"),
            ("Scene3D { Model(\"rig.glb\").locomotion(run: \"jog\") }", "needs a walk clip"),
            ("Scene3D { Model(\"rig.glb\").footIK([\"a\"], speed: 1) }", "unknown .footIK argument speed"),
        ] {
            XCTAssertThrowsError(try LoomCompiler.compile(source), source) { XCTAssertTrue("\($0)".contains(message), "\(source): \($0)") }
        }
    }

    static func stripSource(rig: String, ascii: String) -> String {
        """
        state x = -2.6
        state ballX = 1.5
        on tick(dt) {
            x = x + dt * 1.2
            if x > 2.6 { x = -2.6 }
            ballX = 1.5 * cos(x)
        }
        Scene3D(camera: .perspective(fov: 32, position: [1.2, 2.0, 6.2], target: [0, 0.75, 0]), background: "#1d2330", shadows: true) {
            Light(.ambient, intensity: 0.55)
            Light(.directional, intensity: 1.15, direction: [-0.4, -1, -0.6])
            Mesh(.box).size([12, 0.2, 6]).position([0, -0.1, 0]).color("#5d7a4e").ascii(.grass)
            for i in range(4) key i {
                Mesh(.box).size([0.7, 0.1 + i * 0.07, 1.4]).position([i * 1.15 - 1.5, (0.1 + i * 0.07) / 2, 0]).color("#9a8a70")
            }
            Mesh(.sphere).size(0.22).position([ballX, 1.9, 1.8]).material(.unlit("#f0c84a")).id("ball").ascii(.glow)
            Model("rig.glb").position([x, 0, 0]).rotation([0, 90, 0]).play("idle")\(rig).ascii(.hero).id("hero")
        }\(ascii).frame(width: 420, height: 300)
        """
    }

    func testRenderRigStrips() throws {
        guard let directory = ProcessInfo.processInfo.environment["LOOM_RIG_SHOTS"] else { throw XCTSkip("set LOOM_RIG_SHOTS=<folder> to write strips") }
        let full = ".locomotion(walk: \"walk\", run: \"jog\", idle: \"idle\", speeds: [1.2, 2.8]).footIK([\"foot_L\", \"foot_R\"]).lookAt(target: \"ball\", joints: [\"head\", \"neck\", \"spine_3\"]).springBones([\"scarf_1\", \"scarf_2\", \"scarf_3\", \"scarf_4\", \"scarf_5\"], wind: [1.5, 0, 0.6]).mix(\"breathe\", additive: true)"
        let plain = ".play(\"walk\")"
        let variants: [(String, String, String)] = [
            ("rig-off", plain, ""),
            ("rig-on", full, ""),
            ("rig-on-ascii", full, ".ascii(cell: [5, 9], quiet: 0.6, outline: 0.8, groundDim: 0.4)"),
        ]
        for (name, rig, ascii) in variants {
            let doc = try LoomCompiler.compile(Self.stripSource(rig: rig, ascii: ascii))
            let size = CGSize(width: 420, height: 300)
            let view = LoomView(document: doc, frame: NSRect(origin: .zero, size: size), trust: .app)
            view.startSources()
            view.updateNow()
            let plugin = try XCTUnwrap(view.plugin(LoomScenePlugin.self))
            guard let renderer = plugin.renderer else { throw XCTSkip("Metal is unavailable") }
            let width = Int(size.width * 2), height = Int(size.height * 2)
            let frames = 6
            var strip = [UInt8](repeating: 0, count: width * frames * height * 4)
            for f in 0 ..< frames {
                for _ in 0 ..< (f == 0 ? 30 : 22) {
                    plugin.tick(1 / 60)
                    view.updateNow()
                }
                let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: width, height: height, mipmapped: false)
                descriptor.usage = [.renderTarget, .shaderRead]
                descriptor.storageMode = .shared
                let texture = try XCTUnwrap(renderer.metal.device.makeTexture(descriptor: descriptor))
                plugin.render(dt: 0, snapshot: texture)
                var pixels = [UInt8](repeating: 0, count: width * height * 4)
                texture.getBytes(&pixels, bytesPerRow: width * 4, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
                for y in 0 ..< height {
                    let from = y * width * 4, to = (y * width * frames + f * width) * 4
                    strip.replaceSubrange(to ..< to + width * 4, with: pixels[from ..< from + width * 4])
                }
            }
            Ascii3DTests.writePNG(strip, width: width * frames, height: height, to: URL(fileURLWithPath: directory).appendingPathComponent("\(name).png"))
        }
    }


    func testSpringChainsKeepTheirOwnSettingsAfterAChange() throws {
        let (v, p) = try view("""
            Model("rig.glb").play("idle").springBones(["missing_1", "missing_2"], stiffness: 0.9).springBones(["scarf_1", "scarf_2", "scarf_3"], stiffness: soft).id("hero")
        """, states: "state soft = 0.2")
        p.tick(1 / 60)
        v.runtime.set("soft", .double(0.4))
        v.updateNow()
        p.scene.update()
        p.tick(1 / 60)
        let rig = try XCTUnwrap(p.scene.node("hero")?.rig)
        XCTAssertEqual(rig.chains.count, 1)
        XCTAssertEqual(rig.chains.first?.spec.stiffness ?? 0, 0.4, accuracy: 1e-6)
    }

    func testLeavingLocomotionForAnotherClipKeepsItsPlaySpeed() throws {
        let (v, p) = try view("""
            Model("rig.glb").play(gait, speed: 2).locomotion(walk: "walk").id("hero")
        """, states: "state gait = \"walk\"")
        p.tick(1 / 60)
        p.tick(1 / 60)
        let player = try XCTUnwrap(p.scene.node("hero")?.animPlayer)
        XCTAssertEqual(player.speed, 0)
        v.runtime.set("gait", .string("jog"))
        v.updateNow()
        p.scene.update()
        p.tick(1 / 60)
        XCTAssertEqual(player.clipName, "jog")
        XCTAssertEqual(player.speed, 2)
    }

    func testRemovingLocomotionRestoresThePlaybackSpeed() throws {
        for footIK in ["", ".footIK([\"foot_L\", \"foot_R\"])"] {
            let (v, p) = try view("""
                Model("rig.glb").locomotion(walk: gait)\(footIK).id("hero")
            """, states: "state gait = \"walk\"")
            p.tick(1 / 60)
            p.tick(1 / 60)
            let player = try XCTUnwrap(p.scene.node("hero")?.animPlayer)
            XCTAssertEqual(player.speed, 0)
            v.runtime.set("gait", .string(""))
            v.updateNow()
            p.scene.update()
            p.tick(1 / 60)
            XCTAssertEqual(player.speed, 1)
        }
    }
}

private typealias F2 = SIMD2<Float>
