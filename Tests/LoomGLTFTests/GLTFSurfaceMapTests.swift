import XCTest
import Loom3D
import LoomGLTF
import LoomModelPayload
import LoomUI

final class GLTFSurfaceMapTests: XCTestCase {
    private func png(_ width: Int, _ height: Int, _ pixels: [UInt8]) throws -> Data {
        Data(try XCTUnwrap(LoomPortablePNG.encodeRGBA(width: width, height: height, pixels: pixels)))
    }

    private func model(_ material: [String: Any], images: [Data]) throws -> ModelPreviewPayload {
        var w = GLTFWriter()
        let attributes = ["POSITION": w.floats([0, 0, 0, 1, 0, 0, 0, 1, 0], type: "VEC3", minMax: true), "TEXCOORD_0": w.floats([0, 0, 1, 0, 0, 1], type: "VEC2")]
        for image in images { _ = w.image(png: image) }
        w.materials = [material]
        w.meshes = [["primitives": [["attributes": attributes, "material": 0]]]]
        w.nodes = [["mesh": 0]]
        w.sceneNodes = [0]
        let payload = try GLTFImporter.payload(from: w.glb())
        XCTAssertNoThrow(try payload.validate(limits: .standard))
        XCTAssertEqual(try ModelPreviewPayload.decode(payload.encoded(), limits: .standard), payload)
        XCTAssertGreaterThanOrEqual(try XCTUnwrap(payload.estimatedEncodedBytes()), payload.encoded().count)
        return payload
    }

    private func version(_ payload: ModelPreviewPayload) -> UInt8 { [UInt8](payload.encoded())[4] }

    func testOneImageServesAsOcclusionRoughnessAndMetalness() throws {
        let pixels: [UInt8] = [10, 20, 30, 255, 40, 50, 60, 255]
        let payload = try model(["normalTexture": ["index": 0, "scale": 0.5], "occlusionTexture": ["index": 1],
                                 "pbrMetallicRoughness": ["metallicRoughnessTexture": ["index": 1], "roughnessFactor": 0.75, "metallicFactor": 0.25]],
                                images: [try png(1, 1, [128, 128, 255, 255]), try png(2, 1, pixels)])
        let material = payload.materials[0]
        XCTAssertEqual([material.texture, material.normalTexture, material.finishTexture], [-1, 0, 1])
        XCTAssertEqual([material.normalScale, material.roughness, material.metalness], [0.5, 0.75, 0.25])
        XCTAssertEqual(payload.textures.map { [UInt8]($0.pixels) }, [[128, 128, 255, 255], pixels])
        XCTAssertEqual(version(payload), 3)
    }

    func testDecoderRefusesMapsOutsideTheTextures() throws {
        var payload = try model(["normalTexture": ["index": 0]], images: [try png(1, 1, [128, 128, 255, 255])])
        for (normal, finish, scale) in [(Int32(1), Int32(-1), Float(1)), (0, 1, 1), (0, -1, .nan), (0, -1, .infinity)] {
            (payload.materials[0].normalTexture, payload.materials[0].finishTexture, payload.materials[0].normalScale) = (normal, finish, scale)
            XCTAssertThrowsError(try payload.validate(limits: .standard))
            XCTAssertThrowsError(try ModelPreviewPayload.decode(payload.encoded(), limits: .standard))
        }
    }
}
