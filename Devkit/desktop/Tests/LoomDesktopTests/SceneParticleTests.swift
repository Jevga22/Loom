@testable import LoomDesktop
@testable import LoomRenderer
import Foundation
import LoomCompiler
import LoomCore
import XCTest

final class SceneParticleTests: DesktopTextTestCase {
    override var holdsClock: Bool { true }

    private func scene(_ nodes: String, _ arguments: String = "") -> String {
        "Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: \"#000000\"\(arguments)) { \(nodes) }.frame(width: 200, height: 200)"
    }

    private func painted(_ screen: Screen) throws -> Int {
        let picture = try XCTUnwrap(screen.scenes?.picture(0))
        return stride(from: 0, to: picture.pixels.count, by: 4).count { picture.pixels[$0] > 40 }
    }

    func testTheGlyphsOfParticlesComeFromTheMonospacedFont() throws {
        func inked(_ glyphs: String) throws -> Int {
            let screen = try open(scene("Particles3D(count: 1, area: 0.1, life: 60, size: 3, lit: false, glyphs: \"\(glyphs)\")"))
            return try painted(screen)
        }
        let dot = try inked("."), star = try inked("*"), full = try inked("#")
        XCTAssertGreaterThan(dot, 50)
        XCTAssertGreaterThan(star, dot * 2)
        XCTAssertGreaterThan(full, star)
        XCTAssertGreaterThan(try inked("●"), dot)
    }

    func testTheWeatherModuleDrawsRain() throws {
        let screen = try open("import weather from \"loom:weather\"\n" + scene("Light(.ambient, intensity: 1); weather.Rain(intensity: 0.5)"))
        XCTAssertGreaterThan(try painted(screen), 100)
        XCTAssertGreaterThan(try XCTUnwrap(screen.scenes).bufferBytes, 200 * 200 * 4)
    }
}
