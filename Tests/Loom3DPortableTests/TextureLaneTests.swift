@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import LoomModelPayload
import LoomSIMD
import LoomUI
import XCTest

final class TextureLaneTests: XCTestCase {
    func testAPictureShowsEveryModelWithItsTextureInAllBands() throws {
        let side = 256, mesh = ModelPreviewPayload.Mesh(positions: [-1, -2, 0, 1, -2, 0, 1, 2, 0, -1, 2, 0], normals: [0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1],
                                                        texcoords: [0, 1, 1, 1, 1, 0, 0, 0], indices: [0, 1, 2, 0, 2, 3], material: 0)
        let material = ModelPreviewPayload.Material(color: SIMD4(1, 1, 1, 1), metalness: 0, roughness: 1, texture: 0, lighting: .constant, isDoubleSided: false)
        func sign(_ color: [UInt8]) throws -> Model3DAsset {
            let texture = ModelPreviewPayload.Texture(width: 1, height: 1, pixels: Data(color))
            return try Model3DAsset(id: "sign", payload: ModelPreviewPayload(meshes: [mesh], materials: [material], textures: [texture]))
        }
        let red = try sign([255, 0, 0, 255]), green = try sign([0, 255, 0, 255])
        let source = "Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0])) { Model(\"red\").position([-1, 0, 0]) Model(\"green\").position([1, 0, 0]) }.frame(width: \(side), height: \(side))"
        let runtime = LoomTestPage(document: try LoomCompiler.compile(source), trust: .app), driver = SceneDriver3D(trust: .app)
        driver.scene.modelResolver = { name, _ in name == "red" ? red : green }
        let scene = try runtime.scene3D(CGFloat(side))
        driver.sync(scene)
        XCTAssertTrue(driver.draw(width: side, height: side))
        for y in stride(from: 4, to: side, by: 8) {
            for (x, color) in [(40, [255, 0, 0, 255]), (200, [0, 255, 0, 255])] as [(Int, [UInt8])] {
                let at = (y * side + x) * 4
                XCTAssertEqual(Array(driver.pixels[at..<at + 4]), color, "\(x) \(y)")
            }
        }
    }
}
