import XCTest
import LoomSIMD
import LoomUI
import LoomModelPayload
import Loom3D
@testable import LoomGLTF

final class GLTFImportTests: XCTestCase {
    static let demo = DemoGLTF3D.glb()

    func triangleWriter() -> GLTFWriter {
        var w = GLTFWriter()
        let pos = w.floats([0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 0], type: "VEC3", minMax: true)
        let idx = w.uint16([0, 1, 2], type: "SCALAR")
        w.meshes = [["primitives": [["attributes": ["POSITION": pos], "indices": idx]]]]
        w.nodes = [["mesh": 0]]
        w.sceneNodes = [0]
        return w
    }

    func json(_ object: [String: Any]) -> Data {
        try! JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
    }

    func expectError(_ data: Data, options: GLTFImportOptions = .standard, file: StaticString = #filePath, line: UInt = #line, _ match: (GLTFError) -> Bool) {
        do {
            _ = try GLTFImporter.payload(from: data, options: options)
            XCTFail("expected an error", file: file, line: line)
        } catch let e as GLTFError {
            XCTAssertTrue(match(e), "unexpected \(e)", file: file, line: line)
        } catch {
            XCTFail("unexpected \(error)", file: file, line: line)
        }
    }

    func isMalformed(_ e: GLTFError) -> Bool { if case .malformed = e { return true }; return false }
    func isLimit(_ e: GLTFError) -> Bool { if case .limitExceeded = e { return true }; return false }
    func isUnsupported(_ e: GLTFError) -> Bool { if case .unsupported = e { return true }; return false }

    func testExternalResourcesRejectPercentEncodedTraversalSchemesAndMalformedEscapes() {
        let w = triangleWriter()
        let bin = w.bin
        var resolved = 0
        var opts = GLTFImportOptions.standard
        opts.resolveURI = { _ in
            resolved += 1
            return bin
        }
        for bad in [
            "%2e%2e%5csecret.bin",
            "%5c%5chost%5cshare",
            "C%3a/Windows/win.ini",
            "file%3a/etc/passwd",
            "mesh%00.bin",
            "a/%2e%2e/%ZZ",
        ] {
            let doc = w.document(bufferURI: bad)
            expectError(json(doc), options: opts, isMalformed)
        }
        XCTAssertEqual(resolved, 0)
    }

    func testPositionsBeyondTheAssetBoundAreRejected() throws {
        var far = GLTFWriter()
        let pos = far.floats([0, 0, 0, 2e9, 0, 0, 0, 1, 0], type: "VEC3")
        far.meshes = [["primitives": [["attributes": ["POSITION": pos]]]]]
        far.nodes = [["mesh": 0]]
        far.sceneNodes = [0]
        expectError(far.glb(), isLimit)
        expectError(far.glb(), options: .plugin, isLimit)
        var scaled = triangleWriter()
        scaled.nodes = [["mesh": 0, "scale": [3e9, 1, 1]]]
        expectError(scaled.glb(), options: .plugin, isLimit)
        var edge = triangleWriter()
        edge.nodes = [["mesh": 0, "scale": [1e9, 1, 1]]]
        let payload = try GLTFImporter.payload(from: edge.glb(), options: .plugin)
        let decoded = try ModelPreviewPayload.decode(payload.encoded(), limits: .plugin)
        XCTAssertNoThrow(try Model3DAsset(id: "edge", payload: decoded, limits: .plugin))
    }

    func testMaterialNamesReachThePayload() throws {
        var w = triangleWriter()
        w.materials = [["name": "Scarf.002"], ["name": "bad/name"]]
        let primitive = try XCTUnwrap((w.meshes[0]["primitives"] as? [[String: Any]])?.first)
        var first = primitive, second = primitive
        first["material"] = 0
        second["material"] = 1
        w.meshes[0]["primitives"] = [first, second]
        let payload = try GLTFImporter.payload(from: w.glb())
        XCTAssertEqual(payload.materials.map(\.name), ["Scarf.002", "bad_name"])
        XCTAssertTrue(payload.meshes.allSatisfy { !$0.name.isEmpty }, "mesh node names reach the payload")
        XCTAssertEqual(try ModelPreviewPayload.decode(payload.encoded(), limits: .standard).meshes.map(\.name), payload.meshes.map(\.name))
        XCTAssertEqual(try ModelPreviewPayload.decode(payload.encoded(), limits: .standard).materials.map(\.name), ["Scarf.002", "bad_name"])
    }

    func testDemoImportsWithSkeletonClipsMaterialsAndTexture() throws {
        let payload = try GLTFImporter.payload(from: Self.demo)
        let joints = try XCTUnwrap(payload.skeleton).joints
        XCTAssertEqual(joints.count, 19)
        XCTAssertEqual(joints[0].name, "robot")
        XCTAssertEqual(joints[0].parentIndex, -1)
        XCTAssertTrue(joints.contains { $0.name == "rightHand" })
        XCTAssertTrue(joints.contains { $0.name == "antenna" })
        XCTAssertEqual(payload.meshes.count, 5)
        XCTAssertTrue(payload.meshes.allSatisfy { $0.isSkinned })
        XCTAssertEqual(Set(payload.animations.map(\.name)), Set(DemoGLTF3D.clipNames))
        XCTAssertEqual(payload.materials.count, 4)
        XCTAssertEqual(payload.materials[3].lighting, .constant)
        XCTAssertEqual(payload.materials[2].texture, 0)
        XCTAssertEqual(payload.textures.count, 1)
        XCTAssertEqual(payload.textures[0].width, 256)
        XCTAssertEqual(payload.textures[0].height, 128)
        XCTAssertEqual(payload.materials[0].metalness, 0.55, accuracy: 1e-4)
        XCTAssertEqual(payload.materials[0].color.x, 0xE9 / 255.0, accuracy: 0.01)
        XCTAssertNoThrow(try payload.validate(limits: .plugin))
        XCTAssertNoThrow(try ModelPreviewPayload.decode(payload.encoded(), limits: .plugin))
    }

    func testUnalignedGLBSlicePreservesAllPayloadSections() throws {
        let glb = DemoGLTF3D.glb()
        let framed = Data([1, 2, 3]) + glb + Data([4, 5])
        let slice = framed[3..<(3 + glb.count)]
        XCTAssertTrue(GLTFImporter.isGLB(slice))
        XCTAssertEqual(try GLTFImporter.payload(from: slice, options: .plugin),
                       try GLTFImporter.payload(from: glb, options: .plugin))
    }

    func testSharedMaterialImageKeepsFactorsAndExternalResolverBehavior() throws {
        let png = Data(try XCTUnwrap(LoomPortablePNG.encodeRGBA(width: 1, height: 1, pixels: [0, 128, 64, 255])))

        var w = triangleWriter()
        let texture = w.image(png: png)
        w.textures.append(["source": 0])
        w.materials = [
            ["pbrMetallicRoughness": ["metallicRoughnessTexture": ["index": texture]]],
            ["pbrMetallicRoughness": ["metallicRoughnessTexture": ["index": texture + 1],
                                      "metallicFactor": 0.5, "roughnessFactor": 0.25]],
        ]
        let primitive = try XCTUnwrap((w.meshes[0]["primitives"] as? [[String: Any]])?.first)
        var first = primitive, second = primitive
        first["material"] = 0
        second["material"] = 1
        w.meshes[0]["primitives"] = [first, second]
        let payload = try GLTFImporter.payload(from: w.glb())
        XCTAssertEqual(payload.materials.count, 2)
        XCTAssertEqual(payload.materials[0].roughness, 128.0 / 255, accuracy: 0.01)
        XCTAssertEqual(payload.materials[0].metalness, 64.0 / 255, accuracy: 0.01)
        XCTAssertEqual(payload.materials[1].roughness, payload.materials[0].roughness * 0.25)
        XCTAssertEqual(payload.materials[1].metalness, payload.materials[0].metalness * 0.5)

        w.images[0] = ["uri": "surface.png"]
        var options = GLTFImportOptions.standard
        var resolutions = 0
        options.resolveURI = { filename in
            XCTAssertEqual(filename, "surface.png")
            resolutions += 1
            return png
        }
        let external = try GLTFImporter.payload(from: w.glb(), options: options)
        XCTAssertEqual(external.encoded(), payload.encoded())
        XCTAssertEqual(resolutions, 2)
    }

    func testBindPoseMatchesNodesAndSkinsToIdentity() throws {
        let asset = try Model3DAsset(id: "robot", payload: GLTFImporter.payload(from: Self.demo))
        let skel = try XCTUnwrap(asset.skeleton)
        let hand = try XCTUnwrap(skel.jointIndex(named: "rightHand"))
        let c = skel.bindGlobal[hand].columns.3
        XCTAssertEqual(c.x, 0.25, accuracy: 1e-5)
        XCTAssertEqual(c.y, 0.93, accuracy: 1e-5)
        let player = AnimationPlayer3D(asset: asset)
        player.evaluatePose()
        for m in player.skinMatrices {
            XCTAssertEqual(simd_length(m.columns.3 - F4(0, 0, 0, 1)), 0, accuracy: 1e-4)
        }
        let antenna = try XCTUnwrap(asset.submeshes.first { $0.materialIndex == 3 })
        let j = try XCTUnwrap(skel.jointIndex(named: "antenna"))
        XCTAssertTrue(antenna.vertices.allSatisfy { Int($0.j0) == j && $0.w0 == 1 })
        XCTAssertGreaterThan(antenna.lo.y, 1.85)
    }

    func testClipsAnimateJointsAndRigidNodes() throws {
        let asset = try Model3DAsset(id: "robot", payload: GLTFImporter.payload(from: Self.demo))
        let skel = try XCTUnwrap(asset.skeleton)
        let player = AnimationPlayer3D(asset: asset)
        player.play(clip: "walk")
        player.advance(dt: 0.25)
        player.evaluatePose()
        let thigh = try XCTUnwrap(skel.jointIndex(named: "rightThigh"))
        let foot = try XCTUnwrap(skel.jointIndex(named: "rightFoot"))
        let footPos = player.globalPose[foot].columns.3
        XCTAssertLessThan(footPos.z, -0.1)
        XCTAssertEqual(player.globalPose[thigh].columns.3.y, 0.95 - 0.025 - 0.05, accuracy: 0.01)
        let antenna = try XCTUnwrap(skel.jointIndex(named: "antenna"))
        let axis = player.globalPose[antenna].columns.0
        XCTAssertEqual(axis.x, 0, accuracy: 0.15)
        XCTAssertEqual(abs(axis.z), 1, accuracy: 0.05)
    }

    func testStepAndCubicSamplersAreResampled() throws {
        let payload = try GLTFImporter.payload(from: Self.demo)
        let dance = try XCTUnwrap(payload.animations.first { $0.name == "dance" })
        let wave = try XCTUnwrap(payload.animations.first { $0.name == "wave" })
        XCTAssertEqual(dance.tracks[0].times.count, 9 + 8)
        XCTAssertEqual(wave.tracks[0].times.count, 9)
        let asset = try Model3DAsset(id: "robot", payload: payload)
        let hips = try XCTUnwrap(asset.skeleton?.jointIndex(named: "hips"))
        let player = AnimationPlayer3D(asset: asset)
        player.play(clip: "dance", loop: false)
        player.setTime(0.2499)
        player.evaluatePose()
        let before = player.globalPose[hips].columns.0
        player.setTime(0.2501)
        player.evaluatePose()
        let after = player.globalPose[hips].columns.0
        XCTAssertGreaterThan(simd_length(before - after), 0.5)
        let rotation = try XCTUnwrap(wave.tracks.first)
        let q = SIMD4<Float>(rotation.rotations[4], rotation.rotations[5], rotation.rotations[6], rotation.rotations[7])
        XCTAssertEqual(simd_length(q), 1, accuracy: 1e-4)
    }

    private func assertCardOffsetsSurviveScale(_ scale: Float) throws {
        let inv = 1 / scale
        var w = GLTFWriter()
        let pos = w.floats([0, 0, 0, inv, 0, 0, 0, inv, 0], type: "VEC3")
        let card = w.floats([0, 0, inv, 0, 0, inv], type: "VEC2")
        let idx = w.uint16([0, 1, 2], type: "SCALAR")
        w.meshes = [["primitives": [["attributes": ["POSITION": pos, "_CARD": card], "indices": idx]]]]
        w.nodes = [["mesh": 0, "scale": [scale, scale, scale]]]
        w.sceneNodes = [0]
        let payload = try GLTFImporter.payload(from: w.glb())
        let cards = try XCTUnwrap(payload.meshes.first?.cards)
        XCTAssertEqual(cards.count, 6)
        XCTAssertTrue(cards.allSatisfy(\.isFinite))
        XCTAssertEqual(cards[0], 0, accuracy: 1e-4)
        XCTAssertEqual(cards[1], 0, accuracy: 1e-4)
        XCTAssertEqual(cards[2], 1, accuracy: 1e-4)
        XCTAssertEqual(cards[3], 0, accuracy: 1e-4)
        XCTAssertEqual(cards[4], 0, accuracy: 1e-4)
        XCTAssertEqual(cards[5], 1, accuracy: 1e-4)
    }

    func testCardOffsetsSurviveLargeNodeScaleOverflow() throws {
        try assertCardOffsetsSurviveScale(1e14)
    }

    func testCardOffsetsSurviveTinyNodeScaleUnderflow() throws {
        try assertCardOffsetsSurviveScale(1e-16)
    }

    func testRejectsMalformedContainers() {
        expectError(Data("hello".utf8)) { $0 == .notGLTF }
        expectError(Data(repeating: 0, count: 64)) { $0 == .notGLTF }
        var glb = triangleWriter().glb()
        glb[8] = glb[8] &+ 4
        expectError(glb, isMalformed)
        var chunk = triangleWriter().glb()
        chunk[12] = 0xFF; chunk[13] = 0xFF; chunk[14] = 0xFF; chunk[15] = 0x7F
        expectError(chunk, isMalformed)
        var version = triangleWriter().glb()
        version[4] = 1
        expectError(version, isUnsupported)
        expectError(json(["asset": ["version": "1.0"]]), isUnsupported)
        let deep = "{\"asset\":{\"version\":\"2.0\"},\"x\":" + String(repeating: "[", count: 100) + String(repeating: "]", count: 100) + "}"
        expectError(Data(deep.utf8), isLimit)
    }

    func testTheFileIsAllowedUpToItsLimit() {
        let glb = triangleWriter().glb()
        var options = GLTFImportOptions.standard
        options.limits.maxFileSize = Int64(glb.count)
        XCTAssertNoThrow(try GLTFImporter.payload(from: glb, options: options))
        options.limits.maxFileSize -= 1
        expectError(glb, options: options) { $0 == .limitExceeded("file is larger than \(glb.count - 1) bytes") }
    }
}
