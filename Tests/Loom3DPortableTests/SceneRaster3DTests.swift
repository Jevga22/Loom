@testable import Loom3D
@testable import LoomCore
import LoomSIMD
import XCTest

final class SceneRaster3DTests: XCTestCase {
    private func light(_ kind: Node3D.LightKind, _ color: F3, _ intensity: Float, direction: F3 = .zero, at position: F3 = .zero) -> Node3D {
        let node = Node3D(Element(node: 0, kind: .rect))
        (node.kind, node.lightKind, node.lightColor, node.intensity, node.direction, node.range) = (.light, kind, color, intensity, direction, 8)
        node.world = M3D.trs(position, .zero, F3(1, 1, 1))
        return node
    }

    func testTheLightsOfASceneAreOneSunTheSumOfTheAmbientOnesAndFourPoints() {
        let bulbs = (0..<6).map { light(.point, F3(1, 0.5, 0), 0.5, at: F3(Float($0), 0, 3)) }
        let sun = light(.directional, F3(1, 0.5, 0), 0.5, direction: F3(0, 0, -1)), second = light(.directional, F3(1, 1, 1), 1, direction: F3(0, 0, 1))
        let all = SceneLighting3D(bulbs + [sun, second, light(.ambient, F3(1, 1, 1), 0.5), light(.ambient, F3(0, 0, 1), 0.25)])
        XCTAssertEqual(all.direction, F3(0, 0, -1))
        XCTAssertEqual(all.color, F3(0.5, 0.25, 0))
        XCTAssertEqual(all.ambient, F3(0.5, 0.5, 0.75))
        XCTAssertEqual(all.points, 4)
        XCTAssertEqual([all.pointPos.0, all.pointPos.1, all.pointPos.2, all.pointPos.3], (0..<4).map { F4(Float($0), 0, 3, 8) })
        XCTAssertEqual(all.pointColor.3, F4(0.5, 0.25, 0, 0))
        XCTAssertFalse(all.isDefault)
        XCTAssertTrue(SceneLighting3D([]).isDefault)
    }

    func testEmptyAndOversizedPicturesAreRefused() {
        let raster = SceneRaster3D()
        for (width, height) in [(0, 10), (10, 0), (-1, 5), (SceneRaster3D.maxSide + 1, 1)] { XCTAssertFalse(raster.begin(SceneView3D(), width: width, height: height)) }
        XCTAssertTrue(raster.begin(SceneView3D(), width: 1, height: 1))
        raster.finish()
        XCTAssertEqual(raster.pixels, [0, 0, 0, 0])
    }
}
