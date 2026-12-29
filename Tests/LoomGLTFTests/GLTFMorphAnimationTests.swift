import Loom3D
import LoomGLTF
import LoomModelPayload
import XCTest

final class GLTFMorphAnimationTests: XCTestCase {
    private func morphed(targets: [[Float]] = [[0, 0, 2, 0, 0, 0, 0, 0, 0]], normals: [Float]? = nil, weights: [Float]? = nil) -> GLTFWriter {
        var w = GLTFWriter()
        var attributes = ["POSITION": w.floats([0, 0, 0, 1, 0, 0, 0, 1, 0], type: "VEC3", minMax: true)]
        if normals != nil { attributes["NORMAL"] = w.floats([0, 0, 1, 0, 0, 1, 0, 0, 1], type: "VEC3") }
        let list = targets.map { deltas -> [String: Int] in
            var target = ["POSITION": w.floats(deltas, type: "VEC3")]
            if let normals { target["NORMAL"] = w.floats(normals, type: "VEC3") }
            return target
        }
        w.meshes = [["primitives": [["attributes": attributes, "targets": list]]]]
        if let weights { w.meshes[0]["weights"] = weights.map(Double.init) }
        w.nodes = [["mesh": 0]]
        w.sceneNodes = [0]
        return w
    }

    private func animate(_ w: inout GLTFWriter, _ times: [Float], _ weights: [Float], node: Int = 0, name: String = "blink") {
        let input = w.floats(times, type: "SCALAR"), output = w.floats(weights, type: "SCALAR")
        w.animations.append([
            "name": name,
            "samplers": [["input": input, "output": output, "interpolation": "LINEAR"]],
            "channels": [["sampler": 0, "target": ["node": node, "path": "weights"]]],
        ])
    }

    private func assertEqual(_ a: [Float], _ b: [Float], file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertEqual(a.count, b.count, file: file, line: line)
        for (x, y) in zip(a, b) { XCTAssertEqual(x, y, accuracy: 1e-5, file: file, line: line) }
    }

    func testLinearWeightsKeepEveryTarget() throws {
        var w = morphed(targets: [[0, 0, 2, 0, 0, 0, 0, 0, 0], [0, 0, 0, 3, 0, 0, 0, 0, 0]])
        animate(&w, [0, 1], [0, 1, 0.5, 0.25])
        let payload = try GLTFImporter.payload(from: w.glb())
        XCTAssertEqual(payload.morphClips, [.init(name: "blink", duration: 1, tracks: [.init(meshIndex: 0, times: [0, 1], weights: [0, 1, 0.5, 0.25])])])
        XCTAssertEqual(payload.meshes[0].morphTargets.map(\.positions), [[0, 0, 2, 0, 0, 0, 0, 0, 0], [0, 0, 0, 3, 0, 0, 0, 0, 0]])
        XCTAssertEqual(payload.meshes[0].morphWeights, [0, 0])
        XCTAssertTrue(payload.animations.isEmpty)
        let player = AnimationPlayer3D(asset: try Model3DAsset(id: "blink", payload: payload))
        player.play(clip: "blink", loop: false)
        player.setTime(0.5)
        player.evaluatePose()
        assertEqual(Array(player.morphWeights(submesh: 0)), [0.25, 0.625])
    }

    func testOnlyTheAnimatedNodeOfASharedMeshKeepsTargets() throws {
        var w = morphed(weights: [0.5])
        w.nodes.append(["mesh": 0, "weights": [1]])
        w.sceneNodes = [0, 1]
        animate(&w, [0, 1], [0, 1], node: 1)
        let payload = try GLTFImporter.payload(from: w.glb())
        XCTAssertEqual(payload.meshes.map(\.morphTargets.count), [0, 1])
        XCTAssertEqual(payload.meshes.map { $0.positions[2] }, [1, 2])
        XCTAssertEqual(payload.meshes[1].morphWeights, [1])
        XCTAssertEqual(payload.morphClips[0].tracks.map(\.meshIndex), [1])
    }

    func testInstancesThatShareATurnKeepTheirDeltas() throws {
        var w = morphed(targets: [[1, 0, 0, 0, 0, 0, 0, 0, 0]], normals: [1, 0, 0, 0, 0, 0, 0, 0, 0])
        let scale = w.floats([-2, 1, 1, -2, 1, 1, 1, 1, 1], type: "VEC3"), place = w.floats([0, 0, 0, 5, 0, 0, 9, 0, 0], type: "VEC3")
        w.nodes[0]["extensions"] = ["EXT_mesh_gpu_instancing": ["attributes": ["SCALE": scale, "TRANSLATION": place]]]
        animate(&w, [0, 1], [0, 1])
        let payload = try GLTFImporter.payload(from: w.glb())
        XCTAssertEqual(payload.meshes.map { $0.positions[0] }, [0, 5, 9])
        XCTAssertEqual(payload.meshes.map { $0.morphTargets[0].positions[0] }, [-2, -2, 1])
        XCTAssertEqual(payload.meshes.map { $0.morphTargets[0].normals[0] }, [-0.5, -0.5, 1])
        XCTAssertEqual(payload.meshes[0].indices, payload.meshes[1].indices)
        XCTAssertEqual(payload.morphClips[0].tracks.map(\.meshIndex), [0, 1, 2])
    }

    func testMorphClipsShareNamesWithTheirJointClips() throws {
        var w = morphed()
        animate(&w, [0, 2], [0, 1], name: "a")
        animate(&w, [0, 1], [1, 0], name: "a")
        let input = w.floats([0, 1], type: "SCALAR"), moves = w.floats([0, 0, 0, 1, 0, 0], type: "VEC3")
        var samplers = try XCTUnwrap(w.animations[0]["samplers"] as? [[String: Any]])
        var channels = try XCTUnwrap(w.animations[0]["channels"] as? [[String: Any]])
        samplers.append(["input": input, "output": moves])
        channels.append(["sampler": 1, "target": ["node": 0, "path": "translation"]])
        w.animations[0]["samplers"] = samplers
        w.animations[0]["channels"] = channels
        let payload = try GLTFImporter.payload(from: w.glb())
        XCTAssertEqual(payload.animations.map(\.name), ["a"])
        XCTAssertEqual(payload.animations.map(\.duration), [1])
        XCTAssertEqual(payload.morphClips.map(\.name), ["a", "a_2"])
        let asset = try Model3DAsset(id: "a", payload: payload)
        XCTAssertEqual(asset.clips.map(\.name), ["a", "a_2"])
        XCTAssertEqual(asset.clips.map(\.duration), [2, 1])
    }
}
