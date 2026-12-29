import Foundation
@testable import LoomGLTF
import LoomModelPayload
import XCTest

final class GLTFBorderTests: XCTestCase {
    func testJSONNestingStopsAt128WhateverTheOptionSays() {
        var options = GLTFImportOptions.standard
        options.maxJSONDepth = 1000
        func nested(_ depth: Int) -> Data {
            let arrays = String(repeating: "[", count: depth - 1) + String(repeating: "]", count: depth - 1)
            return Data("{\"asset\":{\"version\":\"2.0\"},\"extras\":\(arrays)}".utf8)
        }
        XCTAssertThrowsError(try GLTFImporter.payload(from: nested(128), options: options)) {
            XCTAssertEqual($0 as? GLTFError, .malformed("model has no triangle meshes"))
        }
        XCTAssertThrowsError(try GLTFImporter.payload(from: nested(129), options: options)) {
            XCTAssertEqual($0 as? GLTFError, .limitExceeded("JSON nesting is deeper than 128"))
        }
    }

    func testEveryNumberGoesToRustInItsPlace() {
        var options = GLTFImportOptions.standard
        XCTAssertEqual(options.maxMorphTargets, 64)
        options.limits.maxFileSize = 1
        options.limits.maxMeshes = 2
        options.limits.maxMaterials = 3
        options.limits.maxTextures = 4
        options.limits.maxVertices = 5
        options.limits.maxTriangles = 6
        options.limits.maxTextureDimension = 7
        options.limits.maxTextureBytes = 8
        options.limits.maxPayloadBytes = 9
        options.limits.maxJoints = 10
        options.limits.maxAnimationClips = 11
        options.limits.maxKeyframesPerTrack = 12
        options.limits.maxTotalKeyframes = 13
        options.limits.maxEventsPerClip = 14
        options.limits.maxNameBytes = 15
        options.limits.maxAnimationDuration = Float(bitPattern: 16)
        options.maxJSONBytes = 17
        options.maxJSONDepth = 18
        options.maxNodes = 19
        options.maxAccessors = 20
        options.maxBufferViews = 21
        options.maxBuffers = 22
        options.maxImages = 23
        options.maxAnimations = 24
        options.maxChannels = 25
        options.maxNodeDepth = 26
        options.maxMorphTargets = 27
        options.maxMorphBytes = 28
        options.maxBufferBytes = 29
        options.maxImageBytes = 30
        options.maxSourceImagePixels = 31
        options.maxReadComponents = 32
        XCTAssertEqual(options.words, (1...32).map { UInt64($0) } + [0])
        options.resolveURI = { _ in nil }
        XCTAssertEqual(options.words.last, 1)
        options.maxJSONDepth = 1000
        XCTAssertEqual(options.words[17], 128)
    }

    func testEachTrustGivesRustItsOwnLimits() {
        let own: [(GLTFImportOptions, [UInt64])] = [
            (.standard, [16 << 20, 48, 32768, 65536, 65536, 64, 128, 64, 49152, 256, 64, 64 << 20, 128 << 20, 64 << 20, 64 << 20, 128 << 20, 0]),
            (.plugin, [4 << 20, 48, 2048, 4096, 4096, 64, 32, 64, 24576, 256, 64, 8 << 20, 8 << 20, 4 << 20, 64 << 20, 16 << 20, 0]),
            (.untrusted, [2 << 20, 48, 1024, 1024, 1024, 64, 16, 16, 3072, 256, 64, 4 << 20, 4 << 20, 2 << 20, 64 << 20, 8 << 20, 0]),
        ]
        for (options, words) in own { XCTAssertEqual(Array(options.words.dropFirst(16)), words) }
    }

    private func model(depth: Int) -> Data {
        var corners = Data()
        for value: Float in [0, 0, 0, 1, 0, 0, 0, 1, 0] {
            for shift in stride(from: 0, to: 32, by: 8) { corners.append(UInt8(truncatingIfNeeded: value.bitPattern >> shift)) }
        }
        let chain = (0..<depth).map { "{\"children\":[\($0 + 1)]}," }.joined()
        let json = """
        {"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[\(chain){"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}],"bufferViews":[{"buffer":0,"byteLength":36}],
        "buffers":[{"byteLength":36,"uri":"data:application/octet-stream;base64,\(corners.base64EncodedString())"}]}
        """
        return Data(json.utf8)
    }

    func testThreadsReadAtOnceThroughTheKeptBuffer() throws {
        let models = [model(depth: 0), model(depth: 3)]
        let expected = try models.map { try GLTFImporter.encodedPayload(from: $0) }
        DispatchQueue.concurrentPerform(iterations: 200) { i in
            XCTAssertEqual(try? GLTFImporter.encodedPayload(from: models[i % 2]), expected[i % 2])
            XCTAssertEqual(try? GLTFImporter.payload(from: models[i % 2]).encoded(), expected[i % 2])
        }
    }

    func testARoundThatAsksNothingNewEndsWithAnError() throws {
        var listed: [UInt8] = [5, 0, 0, 0, 0, 0, 0, 0]
        listed.append(contentsOf: Array("a.bin".utf8))
        var files: [UInt8] = [], given: Set<[UInt8]> = []
        try GLTFImporter.load(listed[...], with: .standard, into: &files, given: &given)
        XCTAssertEqual(given, [Array("a.bin".utf8)])
        XCTAssertThrowsError(try GLTFImporter.load(listed[...], with: .standard, into: &files, given: &given)) {
            XCTAssertEqual($0 as? GLTFError, .malformed("model cannot be read"))
        }
    }
}
