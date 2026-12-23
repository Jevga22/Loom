import Foundation
@testable import LoomAudio
import XCTest

final class AudioSynthTests: XCTestCase {
    func testEngineLoopMatchesIndependentOctaveSaws() throws {
        func saw(_ frequency: Double, at time: Double) -> Double {
            let phase = 2 * Double.pi * frequency * time
            var value = 0.0
            for harmonic in 1...8 {
                let order = Double(harmonic)
                value += sin(phase * order) / order
            }
            return -2 / Double.pi * value
        }

        let clip = try XCTUnwrap(LoomAudioSynth.make("builtin:engine"))
        XCTAssertEqual(clip.channels, 1)
        XCTAssertEqual(clip.frames, 96_000)
        let samples = clip.samples(channel: 0)
        let mismatch = (0..<clip.frames).first { frame in
            let time = Double(frame) / 48_000
            let low = saw(55, at: time)
            let high = saw(110, at: time)
            let rumble = sin(2 * Double.pi * 27.5 * time)
            let expected = Float((low * 0.5 + high * 0.25 + rumble * 0.3) * 0.45)
            return samples[frame].bitPattern != expected.bitPattern
        }
        XCTAssertNil(mismatch)
    }

    func testBuiltinMusicKeepsItsSamplesAtNoteBoundaries() throws {
        let frames = [11_999, 12_000, 12_001, 24_000, 24_001, 96_000, 96_001]
        let tracks: [(String, [Float])] = [
            ("builtin:music1", [0.05341665, 0.05131409, 0.09840129, 0.04079590, 0.01383862, 0.01318817, 0.02085208]),
            ("builtin:music2", [0.03862915, 0.04373150, 0.01191466, 0.04079590, 0.01195571, 0.01318817, 0.02106835]),
        ]
        for (name, expected) in tracks {
            let clip = try XCTUnwrap(LoomAudioSynth.make(name))
            XCTAssertEqual(clip.channels, 2)
            XCTAssertEqual(clip.frames, 384_000)
            XCTAssertEqual(clip.sourceRate, 48_000)
            let channels = (0..<clip.channels).map { clip.samples(channel: $0) }
            for (frame, peak) in zip(frames, expected) {
                let sample = channels.map { abs($0[frame]) }.max() ?? 0
                XCTAssertEqual(sample, peak, accuracy: 0.000001, "\(name) frame \(frame)")
            }
        }
    }

    func testBuiltinsSynthesizeDeterministically() {
        for name in LoomAudioSynth.names {
            let full = "builtin:" + name
            if LoomAudioSynth.isLarge(full) { continue }
            let a = LoomAudioSynth.make(full)!
            let b = LoomAudioSynth.make(full)!
            XCTAssertGreaterThan(a.frames, 1000, name)
            XCTAssertGreaterThan(a.peak(), 0.05, name)
            XCTAssertLessThanOrEqual(a.peak(), 1.5, name)
            XCTAssertEqual(a.samples(channel: 0)[a.frames / 3], b.samples(channel: 0)[b.frames / 3], name)
        }
        XCTAssertNil(LoomAudioSynth.make("builtin:nope"))
        XCTAssertNil(LoomAudioSynth.make("coin"))
        let music = LoomAudioSynth.make("builtin:music1")!
        XCTAssertEqual(music.channels, 2)
        XCTAssertEqual(music.duration, 8, accuracy: 0.01)
    }
}
