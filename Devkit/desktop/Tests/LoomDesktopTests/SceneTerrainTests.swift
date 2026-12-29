@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class SceneTerrainTests: ScreenTestCase {
    func testATapRaisesThePickedTerrainInScenePoints() throws {
        let size = CGSize(width: 96, height: 96)
        let screen = try make("""
        import g3d
        on tap3d(id, x, y, z) {
            g3d.sculpt(id, x, z, 2, 1)
            let hit = g3d.pick(60, 36, true)
            emit("brush", hit.id, hit.y, g3d.height(1, -1, id))
        }
        Scene3D(camera: .ortho(size: 8, position: [0, 10, 0]), shadows: false) {
            Terrain(size: [8, 8], colors: [[0, "#00ff00"], [1, "#ff0000"]]).id("field")
        }.frame(width: 96, height: 96)
        """, size: size, held: true)
        var brush: [Value] = []
        screen.hear { name, args in if name == "brush" { brush = args } }
        hold(GlassHost.capturing, true) { GlassHost.capturing = $0 }
        screen.frame(size, scale: 2, time: 0)
        let scenes = try XCTUnwrap(screen.scenes)
        let before = try XCTUnwrap(scenes.picture(0))
        let pixel = (72 * before.width + 120) * 4
        XCTAssertGreaterThan(before.pixels[pixel + 1], before.pixels[pixel])
        let point = CGPoint(x: 60, y: 36)
        screen.click(point)
        XCTAssertEqual(brush.first, .string("field"))
        XCTAssertEqual(try XCTUnwrap(brush.dropFirst().first?.asDouble), 1, accuracy: 0.001)
        XCTAssertEqual(brush.last?.asDouble, 1)
        screen.frame(size, scale: 2, time: 0)
        let after = try XCTUnwrap(scenes.picture(0))
        XCTAssertGreaterThan(after.pixels[pixel], after.pixels[pixel + 1])
        XCTAssertFalse(scenes.isRunning)
    }
}
