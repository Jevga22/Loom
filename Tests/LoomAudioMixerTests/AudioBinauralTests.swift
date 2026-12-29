import Foundation
@testable import LoomAudio
import LoomUI
import XCTest

final class AudioBinauralTests: XCTestCase {
    private final class Stage {
        let mixer = LoomAudioMixer(offline: true)
        let graph: LoomAudioGraph
        let player: LoomAudioPlayer

        init(binaural: Bool = true, at position: SIMD3<Float> = SIMD3(0, 0, -1)) {
            graph = mixer.makeGraph()
            graph.attach()
            player = graph.makePlayer(.spatial)
            player.usesHRTF = binaural
            player.position = position
        }

        func play(_ clip: LoomAudioClip, loop: Bool = false) {
            player.load(clip, loop: loop, from: 0)
            player.play()
        }
    }

    private func place(_ degrees: Float, distance: Float = 1) -> SIMD3<Float> {
        let angle = degrees * .pi / 180
        return SIMD3(sin(angle), 0, -cos(angle)) * distance
    }

    private func noise(_ frames: Int, seed: UInt64 = 5) -> LoomAudioClip {
        var random = Seeded(state: seed)
        return .mono(name: "noise", samples: (0..<frames).map { _ in .random(in: -0.4...0.4, using: &random) })
    }

    #if canImport(Darwin)
    func testTheFirstBlockAfterSwitchingKeepsNoNewMemory() {
        func blocks() -> Int {
            var statistics = malloc_statistics_t()
            malloc_zone_statistics(nil, &statistics)
            return Int(statistics.blocks_in_use)
        }
        let stages = (0..<300).map { _ in Stage(binaural: false, at: place(50)) }, clip = noise(4000)
        for stage in stages {
            stage.play(clip, loop: true)
            _ = stage.mixer.renderOffline(512)
            stage.player.usesHRTF = true
        }
        let before = blocks()
        for stage in stages { _ = stage.mixer.renderOffline(512) }
        XCTAssertLessThan(blocks() - before, 100)
    }
    #endif

    func testOnlySoundsInASceneTurnBinaural() {
        func render(binaural: Bool, in3D: Bool) -> [Float] {
            let mixer = LoomAudioMixer(offline: true), engine = LoomAudioEngine(offline: true, driver: mixer), session = LoomAudioSession(engine: engine)
            defer { session.close() }
            var settings = session.settings
            settings.hrtf = binaural
            settings.range = 100
            session.update(settings: settings)
            session.play(noise(4000), pitch: 1.2, at: SIMD3(2, 0, 0), spatial3D: in3D)
            session.play(noise(4000, seed: 9), pan: 0.3)
            session.playMusic(noise(4000, seed: 10), fade: 0)
            XCTAssertTrue(engine.pump(frames: 512))
            return mixer.rendered
        }
        XCTAssertEqual(render(binaural: true, in3D: false), render(binaural: false, in3D: false))
        XCTAssertNotEqual(render(binaural: true, in3D: true), render(binaural: false, in3D: true))
    }
}
