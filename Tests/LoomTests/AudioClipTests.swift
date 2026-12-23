import Foundation
@testable import LoomAudio
import LoomAudioPayload
import XCTest

final class AudioClipTests: XCTestCase {
    func testWaveClipOwnsPlanarSamplesAtSourceRate() throws {
        var wave = Data("RIFF".utf8)
        wave.append(contentsOf: [40, 0, 0, 0])
        wave.append(Data("WAVEfmt ".utf8))
        wave.append(contentsOf: [16, 0, 0, 0, 1, 0, 2, 0, 64, 31, 0, 0, 128, 62, 0, 0, 2, 0, 8, 0])
        wave.append(Data("data".utf8))
        wave.append(contentsOf: [4, 0, 0, 0, 128, 0, 192, 64])
        let clip = try LoomAudioClip(name: "effect", wave: wave, limits: .standard)
        XCTAssertEqual(clip.sourceRate, 8000)
        XCTAssertEqual(clip.sourceFrames, 2)
        XCTAssertEqual(clip.samples(channel: 0), [0, 0.5])
        XCTAssertEqual(clip.samples(channel: 1), [-1, -0.5])
        XCTAssertEqual(clip.ownedByteCost, 16)
        XCTAssertThrowsError(try LoomAudioClip(name: "effect", data: wave, limits: .standard))
    }

    func testClipRejectsPayloadsWhoseSamplesDoNotMatchTheHeader() throws {
        let cases = [
            LoomAudioPayload(sampleRate: 48000, channels: 2, frames: 4800, samples: [Float](repeating: 0.1, count: 4800)),
            LoomAudioPayload(sampleRate: 48000, channels: 1, frames: 4800, samples: [Float](repeating: 0.1, count: 4799)),
            LoomAudioPayload(sampleRate: 48000, channels: 1, frames: 4, samples: [Float](repeating: 0.1, count: 5)),
            LoomAudioPayload(sampleRate: 48000, channels: 2, frames: Int.max, samples: [0, 1]),
            LoomAudioPayload(sampleRate: 48000, channels: 1, frames: Int(UInt32.max) + 1, samples: [0]),
            LoomAudioPayload(sampleRate: 0, channels: 1, frames: 2, samples: [0, 0]),
            LoomAudioPayload(sampleRate: -8000, channels: 1, frames: 2, samples: [0, 0]),
            LoomAudioPayload(sampleRate: 1, channels: 1, frames: 1_000_000, samples: [Float](repeating: 0, count: 1_000_000)),
            LoomAudioPayload(sampleRate: 48000, channels: 3, frames: 1, samples: [0, 0, 0]),
            LoomAudioPayload(sampleRate: 48000, channels: 0, frames: 1, samples: []),
        ]
        for payload in cases {
            XCTAssertThrowsError(try LoomAudioClip(name: "bad", payload: payload)) {
                XCTAssertEqual($0 as? LoomAudioPayloadError, .badFormat)
            }
        }
        let clip = try LoomAudioClip(name: "ok", payload: LoomAudioPayload(sampleRate: 48000, channels: 2, frames: 480, samples: [Float](repeating: 0.1, count: 960)))
        XCTAssertEqual(clip.channels, 2)
        XCTAssertEqual(clip.frames, 480)
    }

    func testClipRejectsPayloadsLongerThanTheEngineCanCount() throws {
        func payload(frames: Int) -> LoomAudioPayload {
            LoomAudioPayload(sampleRate: 1, channels: 1, frames: frames, samples: [Float](repeating: 0, count: frames))
        }
        XCTAssertEqual(try LoomAudioClip(name: "longest", payload: payload(frames: 89_478)).frames, 4_294_944_000)
        XCTAssertThrowsError(try LoomAudioClip(name: "longer", payload: payload(frames: 89_479))) {
            XCTAssertEqual($0 as? LoomAudioPayloadError, .badFormat)
        }
    }

    func testLengthIsCountedAtTheEngineRate() throws {
        let clip = try LoomAudioClip(name: "low", payload: LoomAudioPayload(sampleRate: 8000, channels: 1, frames: 2001, samples: [Float](repeating: 0, count: 2001)))
        XCTAssertEqual(clip.sourceRate, 8000)
        XCTAssertEqual(clip.sourceFrames, 2001)
        XCTAssertEqual(clip.frames, 12_006)
        XCTAssertEqual(clip.duration, 0.250125, accuracy: 1e-12)
        let odd = try LoomAudioClip(name: "odd", payload: LoomAudioPayload(sampleRate: 44100, channels: 1, frames: 100, samples: [Float](repeating: 0, count: 100)))
        XCTAssertEqual(odd.frames, 109)
    }

    func testSamplesBuiltInCodeAreNeverEmptyAndStereoSidesMatch() {
        let silence = LoomAudioClip.mono(name: "silence", samples: [])
        XCTAssertEqual(silence.samples(channel: 0), [0])
        XCTAssertEqual(silence.sourceRate, 48_000)

        let stereo = LoomAudioClip.stereo(name: "uneven", left: [1, 2, 3], right: [4, 5])
        XCTAssertEqual(stereo.channels, 2)
        XCTAssertEqual(stereo.samples(channel: 0), [1, 2])
        XCTAssertEqual(stereo.samples(channel: 1), [4, 5])
        XCTAssertEqual(stereo.sourceRate, 48_000)

        let missing = LoomAudioClip.stereo(name: "missing", left: [1], right: [])
        XCTAssertEqual(missing.samples(channel: 0), [0])
        XCTAssertEqual(missing.samples(channel: 1), [0])
    }

    func testPayloadClipsReferenceTheirDataAndMatchOwnedClips() throws {
        let payload = LoomAudioPayload(sampleRate: 16000, channels: 2, frames: 3, samples: [0.25, -3, 0.5, -0.125, 1, 2])
        let framed = Data([9, 9, 9]) + payload.encoded() + Data([9])
        let referenced = try LoomAudioClip(name: "referenced", data: framed[3..<(framed.count - 1)], limits: .plugin)
        let owned = try LoomAudioClip(name: "owned", payload: payload)
        XCTAssertEqual([referenced.ownedByteCost, referenced.referencedByteCost, referenced.byteCost], [0, 40, 40])
        XCTAssertEqual([owned.ownedByteCost, owned.referencedByteCost, owned.byteCost], [24, 0, 24])
        for clip in [referenced, owned] {
            XCTAssertEqual(clip.samples(channel: 0), [0.25, -3, 0.5])
            XCTAssertEqual(clip.samples(channel: 1), [-0.125, 1, 2])
            XCTAssertEqual(clip.peak(), 3)
            XCTAssertEqual(clip.sourceRate, 16_000)
        }
        XCTAssertThrowsError(try LoomAudioClip(name: "cut", data: framed[3..<(framed.count - 2)], limits: .plugin)) {
            XCTAssertEqual($0 as? LoomAudioPayloadError, .truncated)
        }
    }

    func testReadsOutsideTheClipOrTheBufferChangeNothing() throws {
        let payload = LoomAudioPayload(sampleRate: 48000, channels: 1, frames: 4, samples: [1, 2, 3, 4])
        for clip in [try LoomAudioClip(name: "owned", payload: payload), try LoomAudioClip(name: "referenced", data: payload.encoded(), limits: .plugin)] {
            var buffer = [Float](repeating: 9, count: 3)
            for (channel, frame, count, offset) in [(1, 0, 1, 0), (-1, 0, 1, 0), (0, -1, 1, 0), (0, 4, 1, 0), (0, 2, 3, 0), (0, 0, 4, 0), (0, 0, 2, 2), (0, 0, 1, -1), (0, 0, 0, 0), (0, Int.max, 1, 0)] {
                clip.read(channel: channel, from: frame, count: count, into: &buffer, at: offset)
                XCTAssertEqual(buffer, [9, 9, 9], "channel \(channel) frame \(frame) count \(count) offset \(offset)")
            }
            clip.read(channel: 0, from: 2, count: 2, into: &buffer, at: 1)
            XCTAssertEqual(buffer, [9, 3, 4])
        }
    }
}
