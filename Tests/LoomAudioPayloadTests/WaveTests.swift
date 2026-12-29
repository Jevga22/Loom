import Foundation
import LoomAudioPayload
import XCTest

final class WaveTests: XCTestCase {
    private func bytes<T: FixedWidthInteger>(_ value: T) -> Data {
        Data((0..<MemoryLayout<T>.size).map { UInt8(truncatingIfNeeded: value >> ($0 * 8)) })
    }

    private func chunk(_ name: String, _ body: Data) -> Data {
        var result = Data(name.utf8) + bytes(UInt32(body.count)) + body
        if !body.count.isMultiple(of: 2) { result.append(0) }
        return result
    }

    private func wave(_ chunks: Data) -> Data {
        Data("RIFF".utf8) + bytes(UInt32(chunks.count + 4)) + Data("WAVE".utf8) + chunks
    }

    private func format(_ bits: UInt16, channels: UInt16 = 1, tag: UInt16 = 1, precision: UInt16? = nil, mask: UInt32 = 0) -> Data {
        let stride = channels * (bits / 8)
        var body = bytes(precision == nil ? tag : 0xfffe) + bytes(channels) + bytes(UInt32(8000))
        body += bytes(UInt32(stride) * 8000) + bytes(stride) + bytes(bits)
        if let precision {
            body += bytes(UInt16(22)) + bytes(precision) + bytes(mask) + bytes(tag)
            body.append(contentsOf: [0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113])
        } else if tag == 3 {
            body += bytes(UInt16(0))
        }
        return chunk("fmt ", body)
    }

    private func reject(_ input: Data, _ expected: LoomAudioPayloadError = .badFormat, limits: LoomAudioLimits = .untrusted,
                        file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertThrowsError(try LoomAudioPayload.decodeWave(input, limits: limits), file: file, line: line) {
            XCTAssertEqual($0 as? LoomAudioPayloadError, expected, file: file, line: line)
        }
    }

    func testSlicedStereoWithAncillaryChunksRoundTripsThroughPCM() throws {
        let junk = chunk("JUNK", Data([1, 2, 3]))
        let body = chunk("data", Data([0, 128, 64, 192, 255, 1]))
        let file = wave(junk + format(8, channels: 2) + junk + body + chunk("LIST", Data()))
        let input = (Data([1, 2, 3]) + file).dropFirst(3)
        let payload = try LoomAudioPayload.decodeWave(input, limits: .plugin)
        XCTAssertEqual(payload.sampleRate, 8000)
        XCTAssertEqual(payload.frames, 3)
        XCTAssertEqual(payload.channels, 2)
        XCTAssertEqual(payload.samples, [-1, -0.5, Float(127) / 128, 0, 0.5, Float(-127) / 128])
        let pcm = try LoomAudioPayload.pcm(payload.encoded(), limits: .plugin)
        var output: [Float] = [2, 2, 2, 2]
        pcm.read(channel: 1, from: 1, count: 2, into: &output, at: 1)
        XCTAssertEqual(output, [2, 0.5, Float(-127) / 128, 2])
        XCTAssertThrowsError(try LoomAudioPayload.decode(input, limits: .plugin))
    }

    func testExactBudgetsIncludeHeaderAndExpandedSamples() throws {
        let input = wave(format(8, channels: 2) + chunk("data", Data(repeating: 128, count: 16)))
        let exact = LoomAudioLimits(maxFileBytes: input.count, maxSeconds: 0.001, maxPayloadBytes: 80)
        XCTAssertEqual(try LoomAudioPayload.decodeWave(input, limits: exact).byteCount, 80)
        var limits = exact
        limits.maxFileBytes -= 1
        reject(input, .limitExceeded, limits: limits)
        limits = exact
        limits.maxSeconds = 0.00099
        reject(input, .limitExceeded, limits: limits)
        limits = exact
        for budget in [79, 16, Int.min] {
            limits.maxPayloadBytes = budget
            reject(input, .limitExceeded, limits: limits)
        }
        limits = exact
        limits.maxChannels = 1
        reject(input, limits: limits)
        limits = exact
        limits.minSampleRate = 8001
        reject(input, limits: limits)
    }
}
