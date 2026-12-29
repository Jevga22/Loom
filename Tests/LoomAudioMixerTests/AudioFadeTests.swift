import Foundation
@testable import LoomAudio
import XCTest

private final class Output: LoomAudioDevice {
    let isRendering = true
    var started: () -> Void = {}
    func start() -> Bool {
        started()
        return true
    }
    func pause() {}
}

final class AudioFadeTests: XCTestCase {
    private let mixer = LoomAudioMixer(offline: true)
    private lazy var graph = mixer.makeGraph()
    private lazy var session = LoomAudioSession(engine: LoomAudioEngine(offline: true, driver: mixer))
    private let silence = LoomAudioClip(name: "silence", samples: [Float](repeating: 0, count: 10), channels: 1, sourceRate: 48000)

    private func wave(_ frame: Int, _ rate: Int = 48000) -> Float {
        let turns = 100 * Double(frame) / Double(rate)
        return Float(0.5 * sin(turns * 2 * Double.pi))
    }

    private func tone(_ name: String = "tone", frames: Int = 48000, rate: Int = 48000) -> LoomAudioClip {
        LoomAudioClip(name: name, samples: (0..<frames).map { wave($0, rate) }, channels: 1, sourceRate: rate)
    }

    private func render(_ frames: Int, block: Int = 480) -> [Float] {
        var heard: [Float] = []
        while heard.count < frames {
            _ = mixer.renderOffline(min(block, frames - heard.count))
            heard += stride(from: 0, to: mixer.rendered.count, by: 2).map { mixer.rendered[$0] }
        }
        return heard
    }

    private func step(_ samples: [Float]) -> Float { zip(samples, samples.dropFirst()).map { abs($1 - $0) }.max() ?? 0 }

    private func player(_ kind: LoomAudioVoiceKind = .stereo, _ clip: LoomAudioClip? = nil, hrtf: Bool = false, loop: Bool = true,
                        pitch: Float = 1) -> LoomAudioPlayer {
        graph.attach()
        let player = graph.makePlayer(kind)
        player.usesHRTF = hrtf
        player.rate = pitch
        player.load(clip ?? tone(), loop: loop, from: 0)
        player.play()
        return player
    }

    func testVoicesMayEndWhileAnotherThreadRenders() {
        let mixer = mixer, players = (0..<4).map { player(.spatial, tone(rate: $0 % 2 == 0 ? 48000 : 44100), hrtf: $0 > 1) }
        let done = expectation(description: "rendered")
        Thread.detachNewThread {
            var output = [Float](repeating: 0, count: 480), isFine = true
            for _ in 0..<4000 {
                mixer.render(into: &output)
                if !output.allSatisfy({ abs($0) <= 1 }) { isFine = false }
            }
            XCTAssertTrue(isFine)
            done.fulfill()
        }
        for turn in 0..<2000 {
            let player = players[turn % 4]
            player.rate = Float(1 + turn % 7) / 3
            switch turn % 5 {
            case 0: player.pause()
            case 1: player.stop()
            case 2: player.load(tone(frames: 500, rate: 44100), loop: true, from: 0)
            default: player.play()
            }
        }
        wait(for: [done], timeout: 60)
    }

    func testAPauseAStopAndANewClipLeaveThePlayerNotPlaying() {
        let ends: [(LoomAudioPlayer) -> Void] = [{ $0.pause() }, { $0.stop() }, { $0.load(self.silence, loop: false, from: 0) }]
        for end in ends {
            let player = player()
            end(player)
            XCTAssertFalse(player.isPlaying)
            graph.detach()
        }
    }

    func testAStolenVoiceIsFreeAtOnce() {
        let clip = tone()
        for _ in 0..<4 { XCTAssertTrue(session.play(clip, key: "old", loop: false)) }
        _ = render(600)
        let created = session.stats.voicesCreated
        XCTAssertTrue(session.play(clip, key: "new"))
        XCTAssertEqual(session.stats.steals, 1)
        XCTAssertEqual(session.stats.voicesCreated, created)
        XCTAssertEqual(session.activeVoices, 4)
        session.stop(key: "old", fade: 0)
        XCTAssertFalse(session.isPlaying("old"))
        XCTAssertTrue(session.isPlaying("new"))
        XCTAssertEqual(session.activeVoices, 1)
        session.close()
    }

    func testMusicChangesItsLoopWithoutAJump() {
        session.playMusic(tone("song"), fade: 0)
        var sound = render(600)
        session.setMusicLoop(false)
        sound += render(1000)
        XCTAssertLessThan(step(sound), 0.012)
        session.close()
    }

    func testAPausedSessionKeepsItsClockAndItsEnd() {
        session.play(tone(frames: 4800))
        XCTAssertTrue(session.engine.pump(frames: 2400))
        session.setUserPaused(true)
        XCTAssertTrue(session.engine.pump(frames: 48000))
        session.setUserPaused(false)
        XCTAssertEqual(session.activeVoices, 1)
        XCTAssertTrue(session.engine.pump(frames: 2400))
        XCTAssertEqual(session.activeVoices, 1)
        XCTAssertTrue(session.engine.pump(frames: 2400))
        XCTAssertEqual(session.activeVoices, 0)
        session.close()
    }

    func testAnOutputThatStartsAgainDoesNotPlayAnOldEnd() {
        let device = Output()
        LoomAudioMixer.makeDevice = { _ in device }
        defer { LoomAudioMixer.makeDevice = nil }
        for rendersAtOnce in [false, true] {
            let mixer = LoomAudioMixer(offline: false), graph = mixer.makeGraph(), player = graph.makePlayer(.stereo)
            graph.attach()
            XCTAssertTrue(mixer.start())
            player.load(tone(), loop: true, from: 0)
            player.play()
            var output = [Float](repeating: 0, count: 1200)
            mixer.render(into: &output)
            player.stop()
            mixer.pause()
            if rendersAtOnce { device.started = { mixer.render(into: &output) } }
            XCTAssertTrue(mixer.start())
            if !rendersAtOnce { mixer.render(into: &output) }
            XCTAssertEqual(output, [Float](repeating: 0, count: 1200))
            device.started = {}
            mixer.stop()
        }
    }

    func testALiveOutputFreesAnEndThatWasStillHeard() {
        let device = Output()
        LoomAudioMixer.makeDevice = { _ in device }
        defer { LoomAudioMixer.makeDevice = nil }
        let mixer = LoomAudioMixer(offline: false), graph = mixer.makeGraph(), player = graph.makePlayer(.stereo)
        graph.attach()
        XCTAssertTrue(mixer.start())
        player.load(tone(), loop: true, from: 0)
        player.play()
        var output = [Float](repeating: 0, count: 960), short = [Float](repeating: 0, count: 8)
        mixer.render(into: &output)
        player.stop()
        mixer.render(into: &short)
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.35))
        XCTAssertGreaterThan(player.bufferBytes, 0)
        mixer.render(into: &output)
        let end = Date(timeIntervalSinceNow: 5)
        while player.bufferBytes > 0, Date() < end { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.02)) }
        XCTAssertEqual(player.bufferBytes, 0)
        mixer.stop()
    }
}
