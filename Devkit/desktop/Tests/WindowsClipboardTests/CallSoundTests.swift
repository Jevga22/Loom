#if LOOM_PLATFORM_SERVICES
import Foundation
import PlatformServices
import PlatformWindows
import XCTest
@testable import WindowsClipboard
#if os(Windows)
import CLoomHost
#endif

final class CallSoundTests: XCTestCase {
    private final class FakeLoopbackSource: WindowsCallSoundSource {
        private let condition = NSCondition()
        private var chunks: [[Float]] = []
        private var closed = false
        private(set) var closeCount = 0
        var onClose: (() -> Void)?

        func push(_ samples: [Float]) {
            condition.withLock {
                chunks.append(samples)
                condition.broadcast()
            }
        }

        func read() -> [Float]? {
            let deadline = Date(timeIntervalSinceNow: 0.01)
            condition.lock()
            defer { condition.unlock() }
            while chunks.isEmpty && !closed {
                if !condition.wait(until: deadline) { return closed ? nil : [] }
            }
            if !chunks.isEmpty { return chunks.removeFirst() }
            return nil
        }

        func close() {
            let callback: (() -> Void)? = condition.withLock {
                closed = true
                closeCount += 1
                condition.broadcast()
                return onClose
            }
            callback?()
        }
    }

    private final class FakeLoopbackHost: WindowsCallSoundHost {
        let build: Int
        let source = FakeLoopbackSource()

        init(build: Int = 22_631) { self.build = build }

        func open() throws -> WindowsCallSoundSource { source }
    }

    func testUnsupportedWindowsBuildThrowsUnsupported() {
        let host = FakeLoopbackHost(build: 18_362)
        let platform = WindowsPlatform(FakeOwner(), callSound: host)
        XCTAssertFalse(platform.callSound.isSupported)
        XCTAssertThrowsError(try platform.callSound.makeTap(queue: DispatchQueue(label: "callsound.unsupported"), includesMicrophone: { false }, handler: { _ in })) { error in
            XCTAssertEqual(error as? PlatformCallSoundError, .unsupported)
        }
    }

    func testSupportedWindowsBuildReportsSupported() {
        let host = FakeLoopbackHost(build: 22_631)
        let platform = WindowsPlatform(FakeOwner(), callSound: host)
        XCTAssertTrue(platform.callSound.isSupported)
    }

    #if !os(Windows)
    func testNonWindowsForwardsBaseCallSound() {
        let base = Platform.current
        let platform = WindowsPlatform(FakeOwner())
        XCTAssertTrue(platform.callSound === base.callSound)
    }
    #endif

    #if os(Windows)
    func testWindowsPlatformInstallsWindowsCallSound() {
        let saved = Platform.current
        defer { Platform.install(saved) }
        WindowsPlatform.install()
        XCTAssertTrue(Platform.current.callSound is WindowsCallSound)
        XCTAssertEqual(Platform.current.callSound.isSupported, WindowsCallSound().isSupported)
    }

    func testWindowsCallSoundDeliversLoopbackAndHostMicrophoneAndRespectsMute() throws {
        let loopback = FakeLoopbackHost()
        let devices = HeadlessCaptureDevices(microphones: [HeadlessMicrophoneInput(uniqueID: "mic")])
        let loopbackClosed = expectation(description: "loopback closed on stop")
        var didCloseLoopback = false
        let hookLock = NSLock()

        loopback.source.onClose = {
            hookLock.withLock {
                guard !didCloseLoopback else { return }
                didCloseLoopback = true
                loopbackClosed.fulfill()
            }
        }

        let platform = WindowsPlatform(FakeOwner(), devices: devices, callSound: loopback)
        let queue = DispatchQueue(label: "callsound.delivery")
        let stateLock = NSLock()
        var allowMic = true
        let bothArrived = expectation(description: "remote and local streams")
        let mutedArrived = expectation(description: "remote only when muted")
        var fulfilledBoth = false
        var fulfilledMuted = false

        let tap = try platform.callSound.makeTap(queue: queue, includesMicrophone: {
            stateLock.withLock { allowMic }
        }, handler: { streams in
            stateLock.withLock {
                if !fulfilledBoth,
                   streams.contains(where: { $0.isRemote && $0.samples.contains(where: { $0 != 0 }) }),
                   streams.contains(where: { !$0.isRemote && $0.samples.contains(where: { $0 != 0 }) }) {
                    fulfilledBoth = true
                    bothArrived.fulfill()
                } else if fulfilledBoth, !allowMic, !fulfilledMuted,
                          streams.contains(where: { $0.isRemote }),
                          !streams.contains(where: { !$0.isRemote }) {
                    fulfilledMuted = true
                    mutedArrived.fulfill()
                }
            }
        })

        try tap.start()
        XCTAssertEqual(tap.sampleRate, 48_000)

        let remoteChunk = [Float](repeating: 0.25, count: 960)
        loopback.source.push(remoteChunk)
        func pushUntil(_ done: () -> Bool) {
            let deadline = Date(timeIntervalSinceNow: 5)
            while !done(), Date() < deadline {
                devices.opened.first?.playTone(seconds: 0.01, amplitude: 12_000)
                loopback.source.push(remoteChunk)
                Thread.sleep(forTimeInterval: 0.005)
            }
        }
        pushUntil { stateLock.withLock { fulfilledBoth } }
        wait(for: [bothArrived], timeout: 5)
        let microphone = try XCTUnwrap(devices.opened.first)

        stateLock.withLock { allowMic = false }
        loopback.source.push(remoteChunk)
        wait(for: [mutedArrived], timeout: 5)
        pushUntil { microphone.isStopped }
        XCTAssertTrue(microphone.isStopped)

        tap.stop()
        wait(for: [loopbackClosed], timeout: 5)
        XCTAssertEqual(devices.opened.count, 1)
        XCTAssertGreaterThanOrEqual(loopback.source.closeCount, 1)
    }

    func testLiveProcessLoopbackStartsAndStopsOnWindows() throws {
        let saved = Platform.current
        defer { Platform.install(saved) }
        WindowsPlatform.install()
        try XCTSkipUnless(Platform.current.callSound.isSupported, "This Windows build has no process loopback")
        let tap = try Platform.current.callSound.makeTap(queue: DispatchQueue(label: "callsound.live"), includesMicrophone: { false }, handler: { _ in })
        try tap.start()
        Thread.sleep(forTimeInterval: 0.1)
        tap.stop()
    }
    #endif
}
#endif
