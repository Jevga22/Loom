import Foundation
@testable import LoomAudio
import LoomAudioPayload
import LoomCore
import XCTest

final class AudioLibraryTests: XCTestCase {
    private static let mebibyte = 1_048_576

    override func setUp() {
        super.setUp()
        LoomAudioLibrary.clearCache()
    }

    override func tearDown() {
        LoomAudioLibrary.clearCache()
        super.tearDown()
    }

    private func owned(mebibytes: Int) -> LoomAudioClip {
        .mono(name: "owned", samples: [Float](repeating: 0, count: mebibytes * Self.mebibyte / 4))
    }

    private func store(_ clip: LoomAudioClip, as name: String, scope: String = "app") {
        LoomAudioLibrary.build(scope: scope, name: name, make: { clip }, async: false) { XCTAssertTrue($0 === clip) }
    }

    private func cachedNames(_ names: [String], scope: String = "app") -> [String] {
        names.filter { LoomAudioLibrary.cached(scope: scope, name: $0) != nil }
    }

    private func settle() {
        let finished = expectation(description: "builds finished")
        LoomAudioLibrary.buildQueue.async { DispatchQueue.main.async { finished.fulfill() } }
        wait(for: [finished], timeout: 30)
    }

    func testUnheldScopesAreNotCachedAndClearingEmptiesTheCache() {
        let data = LoomAudioPayload(sampleRate: 48000, channels: 1, frames: 4800, samples: [Float](repeating: 0.1, count: 4800)).encoded()
        var clip: LoomAudioClip?
        LoomAudioLibrary.load(scope: "gone", name: "a", data: data, limits: .plugin) { clip = $0 }
        XCTAssertNotNil(clip)
        XCTAssertNil(LoomAudioLibrary.cached(scope: "gone", name: "a"))
        LoomAudioLibrary.hold(scope: "kept")
        LoomAudioLibrary.hold(scope: "kept")
        LoomAudioLibrary.load(scope: "kept", name: "a", data: data, limits: .plugin) { clip = $0 }
        LoomAudioLibrary.release(scope: "kept")
        XCTAssertNotNil(LoomAudioLibrary.cached(scope: "kept", name: "a"))
        LoomAudioLibrary.release(scope: "kept")
        XCTAssertNil(LoomAudioLibrary.cached(scope: "kept", name: "a"))
        LoomAudioLibrary.build(scope: "builtin", name: "builtin:coin", make: { LoomAudioSynth.make("builtin:coin") }, async: false) { _ in }
        XCTAssertGreaterThan(LoomAudioLibrary.cachedByteCount, 0)
        LoomAudioLibrary.clearCache()
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 0)
    }

    func testAScopeLeavesTheCacheWithoutTouchingTheOthers() {
        let clip = owned(mebibytes: 1)
        LoomAudioLibrary.hold(scope: "room")
        store(clip, as: "a", scope: "room")
        store(clip, as: "b", scope: "room")
        store(clip, as: "a")
        store(clip, as: "a", scope: "builtin")
        XCTAssertEqual(LoomAudioLibrary.cachedClipCount, 4)
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 4_194_304)

        LoomAudioLibrary.release(scope: "lobby")
        XCTAssertEqual(LoomAudioLibrary.cachedClipCount, 4)
        LoomAudioLibrary.release(scope: "room")
        XCTAssertEqual(cachedNames(["a", "b"], scope: "room"), [])
        XCTAssertEqual(cachedNames(["a"]), ["a"])
        XCTAssertEqual(cachedNames(["a"], scope: "builtin"), ["a"])
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 2_097_152)

        store(clip, as: "c", scope: "room")
        XCTAssertEqual(LoomAudioLibrary.cachedClipCount, 2)
        LoomAudioLibrary.evict(scope: "app")
        XCTAssertEqual(LoomAudioLibrary.cachedClipCount, 1)
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 1_048_576)
    }

    func testOwnedClipsStayWithinTheirBudgetOldestFirst() {
        let clip = owned(mebibytes: 8)
        for name in ["a", "b", "c"] { store(clip, as: name) }
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 25_165_824)
        XCTAssertNotNil(LoomAudioLibrary.cached(scope: "app", name: "a"))
        store(clip, as: "d")
        XCTAssertEqual(cachedNames(["a", "b", "c", "d"]), ["b", "c", "d"])
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 25_165_824)

        store(owned(mebibytes: 9), as: "e")
        XCTAssertEqual(cachedNames(["b", "c", "d", "e"]), ["d", "e"])
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 17_825_792)

        store(owned(mebibytes: 25), as: "huge")
        XCTAssertEqual(cachedNames(["d", "e", "huge"]), ["d", "e"])
    }

    func testReferencedPayloadsHaveTheirOwnBudget() throws {
        var payload = Data([0x54, 0x47, 0x41, 0x31, 1, 0, 1, 0, 0x80, 0xbb, 0, 0, 0xfc, 0xff, 0x3f, 0])
        payload.append(Data(count: 16 * Self.mebibyte - 16))
        let clip = try LoomAudioClip(name: "referenced", data: payload, limits: .standard)
        XCTAssertEqual(clip.referencedByteCost, 16_777_216)
        store(owned(mebibytes: 1), as: "first")
        let names = (0..<8).map { "p\($0)" }
        for name in names { store(clip, as: name) }
        XCTAssertEqual(LoomAudioLibrary.cachedReferencedByteCount, 134_217_728)
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 1_048_576)
        XCTAssertEqual(LoomAudioLibrary.cachedClipCount, 9)

        store(clip, as: "p8")
        XCTAssertEqual(cachedNames(["first"] + names + ["p8"]), ["p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8"])
        XCTAssertEqual(LoomAudioLibrary.cachedReferencedByteCount, 134_217_728)
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 0)

        LoomAudioLibrary.clearCache()
        XCTAssertEqual(LoomAudioLibrary.cachedReferencedByteCount, 0)
        XCTAssertEqual(LoomAudioLibrary.cachedClipCount, 0)
    }

    func testLoadsOfOneSoundShareASingleBuild() {
        let clip = owned(mebibytes: 1)
        var builds = 0
        var delivered: [LoomAudioClip?] = []
        for _ in 0..<3 {
            LoomAudioLibrary.build(scope: "app", name: "shared", make: { builds += 1; return clip }, async: true) { delivered.append($0) }
        }
        XCTAssertEqual(delivered.count, 0)
        XCTAssertNil(LoomAudioLibrary.cached(scope: "app", name: "shared"))
        settle()
        XCTAssertEqual(builds, 1)
        XCTAssertEqual(delivered.count, 3)
        XCTAssertTrue(delivered.allSatisfy { $0 === clip })
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 1_048_576)

        LoomAudioLibrary.build(scope: "app", name: "shared", make: { builds += 1; return nil }, async: true) { delivered.append($0) }
        XCTAssertEqual(delivered.count, 4)
        XCTAssertTrue(delivered.last.flatMap { $0 } === clip)
        XCTAssertEqual(builds, 1)
    }

    func testAFailedBuildIsDeliveredAndTriedAgain() {
        var results: [LoomAudioClip?] = []
        LoomAudioLibrary.build(scope: "app", name: "broken", make: { nil }, async: true) { results.append($0) }
        settle()
        XCTAssertEqual(results.count, 1)
        XCTAssertNil(results.first.flatMap { $0 })
        LoomAudioLibrary.load(scope: "app", name: "broken", data: Data([1, 2, 3]), limits: .standard) { results.append($0) }
        XCTAssertEqual(results.count, 2)
        XCTAssertNil(results.last.flatMap { $0 })
        XCTAssertEqual(LoomAudioLibrary.cachedClipCount, 0)
        let clip = owned(mebibytes: 1)
        store(clip, as: "broken")
        XCTAssertTrue(LoomAudioLibrary.cached(scope: "app", name: "broken") === clip)
    }

    func testAScopeReleasedWhileItsSoundLoadsIsNotCached() {
        LoomAudioLibrary.hold(scope: "closing")
        let clip = owned(mebibytes: 1)
        var delivered: LoomAudioClip?
        LoomAudioLibrary.build(scope: "closing", name: "late", make: { clip }, async: true) { delivered = $0 }
        LoomAudioLibrary.release(scope: "closing")
        settle()
        XCTAssertTrue(delivered === clip)
        XCTAssertEqual(LoomAudioLibrary.cachedClipCount, 0)
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 0)
    }

    func testAClipStoredTwiceIsCountedOnce() {
        let slow = owned(mebibytes: 2), quick = owned(mebibytes: 1)
        LoomAudioLibrary.build(scope: "app", name: "twice", make: { slow }, async: true) { XCTAssertTrue($0 === slow) }
        store(quick, as: "twice")
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 1_048_576)
        settle()
        XCTAssertTrue(LoomAudioLibrary.cached(scope: "app", name: "twice") === slow)
        XCTAssertEqual(LoomAudioLibrary.cachedClipCount, 1)
        XCTAssertEqual(LoomAudioLibrary.cachedByteCount, 2_097_152)
    }

    func testRegisteredPayloadsAreDecodedOnFirstUse() {
        let name = "bell-\(UUID().uuidString)"
        defer { LoomAudioLibrary.unregister(name: name) }
        XCTAssertFalse(LoomAudioLibrary.hasRegistered(name))
        LoomAudioLibrary.registerPayload(name: name, data: Data([1, 2, 3]))
        XCTAssertTrue(LoomAudioLibrary.hasRegistered(name))
        XCTAssertNil(LoomAudioLibrary.registeredClip(name))

        LoomAudioLibrary.registerPayload(name: name, data: LoomAudioPayload(sampleRate: 8000, channels: 1, frames: 2, samples: [0.5, -1]).encoded())
        let decoded = LoomAudioLibrary.registeredClip(name)
        XCTAssertEqual(decoded?.samples(channel: 0), [0.5, -1])
        LoomAudioLibrary.clearCache()
        XCTAssertTrue(LoomAudioLibrary.registeredClip(name) === decoded)

        let replacement = LoomAudioClip.mono(name: name, samples: [1])
        LoomAudioLibrary.register(name: name, clip: replacement)
        XCTAssertTrue(LoomAudioLibrary.registeredClip(name) === replacement)
        LoomAudioLibrary.unregister(name: name)
        XCTAssertFalse(LoomAudioLibrary.hasRegistered(name))
        XCTAssertNil(LoomAudioLibrary.registeredClip(name))
    }

    func testPayloadLimitsFollowTrust() {
        XCTAssertEqual(LoomAudioLibrary.limits(for: .untrusted).maxSeconds, 8)
        XCTAssertEqual(LoomAudioLibrary.limits(for: .user).maxSeconds, 60)
        XCTAssertEqual(LoomAudioLibrary.limits(for: .app).maxSeconds, 600)
    }
}
