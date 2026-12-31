#if os(Linux) && LOOM_PLATFORM_SERVICES
import Foundation
@testable import HostInput
import PlatformServices
import XCTest

final class HostCaptureDevicesTests: XCTestCase {
    private final class Listing {
        private let lock = NSLock()
        private var text = ""
        private var count = 0
        var reads: Int { lock.withLock { count } }
        func set(_ new: String) { lock.withLock { text = new } }
        func read() -> String { lock.withLock { count += 1; return text } }
    }

    private final class Answer { var text = "" }

    private final class Server {
        private static let script = """
        import os, socket, struct, sys
        def u32(n): return b'L' + struct.pack('>I', n)
        def text(s): return b't' + s + bytes(1) if s else b'N'
        spec, mono, none, usec = b'a' + bytes([3, 1]) + struct.pack('>I', 48000), b'm' + bytes([1, 0]), 0xffffffff, b'U' + bytes(8)
        listener = socket.socket(socket.AF_UNIX)
        listener.bind(sys.argv[1])
        listener.listen()
        print('ready', flush=True)
        peer = listener.accept()[0]
        stream = peer.makefile('rb')
        def read():
            header = stream.read(20)
            return stream.read(struct.unpack('>I', header[:4])[0]) if len(header) == 20 else b''
        def send(body, channel=none): peer.sendall(struct.pack('>5I', len(body), channel, 0, 0, 0) + body)
        def reply(body): read(); send(u32(2) + u32(0) + body)
        if sys.argv[2] == 'denied':
            read()
            send(u32(0) + u32(0) + u32(1))
        elif sys.argv[2] == 'record':
            reply(u32(13))
            reply(u32(1))
            reply(u32(4) + text(b'mic') + text(b'') + spec + mono + u32(none) + b'v' + bytes([1]) + struct.pack('>I', 65536) + b'0' + u32(none) + text(b'') + usec + text(b'') + u32(0) + b'PN' + usec)
            reply(text(b'') * 4 + spec + text(b'') + text(b'mic') + u32(0))
            reply(u32(5) + u32(1) + u32(0) + u32(0) + spec + mono + u32(4) + text(b'mic') + b'0' + usec)
            read()
            for line in sys.stdin:
                words = line.split()
                if words[0] == 'sound': send(bytes(i % 251 for i in range(int(words[1]))), 5)
                if words[0] == 'kill': send(u32(65) + u32(none) + u32(5))
                if words[0] == 'end': break
            while read(): pass
            print('closed', flush=True)
        """

        private let process = Process()
        private let input = Pipe()
        private let output = Pipe()
        private let socket = NSTemporaryDirectory() + "pulse-" + UUID().uuidString.prefix(8)

        init(_ mode: String) throws {
            process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
            process.arguments = ["-I", "-c", Self.script, socket, mode]
            process.standardInput = input
            process.standardOutput = output
            try process.run()
            XCTAssertEqual(line(), "ready")
            setenv("PULSE_SERVER", "unix:" + socket, 1)
        }

        deinit {
            unsetenv("PULSE_SERVER")
            process.terminate()
            process.waitUntilExit()
            try? FileManager.default.removeItem(atPath: socket)
        }

        func tell(_ command: String) { input.fileHandleForWriting.write(Data((command + "\n").utf8)) }

        func line() -> String {
            let read = DispatchSemaphore(value: 0), handle = output.fileHandleForReading
            let answer = Answer()
            DispatchQueue.global().async {
                answer.text = String(decoding: handle.availableData, as: UTF8.self).trimmingCharacters(in: .newlines)
                read.signal()
            }
            guard read.wait(timeout: .now() + 5) == .success else { return "no answer" }
            return answer.text
        }

        func isClosed() -> Bool {
            tell("end")
            return line() == "closed"
        }
    }

    private let queue = DispatchQueue(label: "host-capture-devices-tests")
    private let listing = Listing()

    private func devices() -> HostCaptureDevices {
        let devices = HostCaptureDevices()
        devices.listing = listing.read
        return devices
    }

    private func samples(_ count: Int) -> [UInt8] { (0 ..< count).map { UInt8($0 % 251) } }

    func testWithoutDevicesEveryListAndDefaultIsEmpty() {
        let devices = devices()
        XCTAssertTrue(devices.cameras(includingMuxed: true).isEmpty)
        XCTAssertTrue(devices.microphones.isEmpty)
        XCTAssertNil(devices.defaultCamera)
        XCTAssertNil(devices.defaultMicrophone)
        XCTAssertEqual(devices.audioOutputs, [])
        XCTAssertEqual(devices.defaultAudioOutputID, "")
    }

    func testCamerasAndMicrophonesCarryTheirFlagsAndOnlyAMarkedDeviceIsTheDefault() throws {
        let devices = devices()
        listing.set("camera\tc\tCamera\t\t\nmicrophone\tm\tMicrophone\t0\t0\noutput\to\tSpeakers\t1\t3\n")
        let camera = try XCTUnwrap(devices.cameras(includingMuxed: false).first)
        let microphone = try XCTUnwrap(devices.microphones.first)
        XCTAssertEqual([camera.uniqueID, camera.localizedName, microphone.uniqueID, microphone.localizedName], ["c", "Camera", "m", "Microphone"])
        XCTAssertTrue(camera.capturesVideo)
        XCTAssertFalse(microphone.capturesVideo)
        for device in [camera, microphone] {
            XCTAssertTrue(device.isConnected)
            XCTAssertFalse(device.isSuspended)
            XCTAssertFalse(device.capturesMuxedMedia)
        }
        XCTAssertEqual(devices.audioOutputs, [PlatformAudioOutput(id: 259, uniqueID: "o", localizedName: "Speakers")])
        XCTAssertNil(devices.defaultMicrophone)
        XCTAssertEqual(devices.defaultAudioOutputID, "")
        listing.set("microphone\tm\tMicrophone\tdefault\t\noutput\to\tSpeakers\tdefault\t\n")
        XCTAssertEqual(devices.defaultMicrophone?.uniqueID, "m")
        XCTAssertEqual(devices.defaultAudioOutputID, "o")
    }

    func testDeviceObserversHearOnlyChangesOnTheirQueueAndNothingAfterCancellation() {
        let changed = DispatchSemaphore(value: 0), queue = queue
        listing.set("camera\ta\tA\t\t\n")
        let observation = devices().observeChanges(on: queue) {
            dispatchPrecondition(condition: .onQueue(queue))
            changed.signal()
        }
        XCTAssertEqual(changed.wait(timeout: .now() + 3.5), .timedOut)
        XCTAssertGreaterThan(listing.reads, 1)
        listing.set("camera\tb\tB\t\t\n")
        XCTAssertEqual(changed.wait(timeout: .now() + 5), .success)
        observation.cancel()
        listing.set("")
        XCTAssertEqual(changed.wait(timeout: .now() + 3.5), .timedOut)
    }

    func testPlaybackRateObserversHearChangesOnTheMainQueueAndNothingAfterCancellation() {
        let lock = NSLock()
        var asked: [[String]] = [], next = (known: "48000", changed: false)
        let devices = devices()
        devices.rates = { outputs, known in
            lock.withLock {
                asked.append([outputs, known])
                return next
            }
        }
        var event = expectation(description: "No change")
        event.isInverted = true
        let observation = devices.observeSampleRates(of: [PlatformAudioOutput(id: 259, uniqueID: "o", localizedName: "Speakers")]) {
            XCTAssertTrue(Thread.isMainThread)
            event.fulfill()
        }
        wait(for: [event], timeout: 3.5)
        event = expectation(description: "Playback rate changed")
        lock.withLock { next = ("44100", true) }
        wait(for: [event], timeout: 5)
        XCTAssertEqual(lock.withLock { Array(asked.prefix(2)) }, [["1\t3", ""], ["1\t3", "48000"]])
        event = expectation(description: "Nothing after cancellation")
        event.isInverted = true
        observation.cancel()
        lock.withLock { next = ("96000", true) }
        wait(for: [event], timeout: 3.5)
    }

    func testOutputsWithoutAStreamAreNotWatched() {
        var asked = 0
        let devices = devices()
        devices.rates = { _, _ in
            asked += 1
            return ("", false)
        }
        let observation = devices.observeSampleRates(of: []) { XCTFail("nothing to hear") }
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 3.5))
        XCTAssertEqual(asked, 1)
        observation.cancel()
    }

    func testMicrophoneSoundArrivesInOrderOnTheQueueOfTheCallerAndItsLossIsLast() throws {
        let server = try Server("record"), queue = queue
        var sound: [UInt8] = [], lost = 0, late = 0
        let ended = expectation(description: "lost")
        let microphone = try devices().startMicrophone(uniqueID: nil, on: queue) {
            dispatchPrecondition(condition: .onQueue(queue))
            switch $0 {
            case let .sound(block):
                sound += block
                late += lost
            case .lost:
                lost += 1
                ended.fulfill()
            case .routeChanged: XCTFail("the server never reroutes")
            }
        }
        XCTAssertEqual(microphone.sampleRate, 48_000)
        server.tell("sound 20000")
        server.tell("sound 2")
        server.tell("kill")
        wait(for: [ended], timeout: 5)
        queue.sync {}
        XCTAssertEqual(sound, samples(20_000) + samples(2))
        XCTAssertEqual([lost, late], [1, 0])
        XCTAssertTrue(server.isClosed())
        microphone.stop()
    }

    func testStoppingInACallbackDropsWhatIsStillQueued() throws {
        let server = try Server("record"), queue = queue
        var microphone: PlatformMicrophone?, events = 0
        let heard = expectation(description: "heard")
        try queue.sync {
            microphone = try devices().startMicrophone(uniqueID: nil, on: queue) { _ in
                events += 1
                microphone?.stop()
                if events == 1 { heard.fulfill() }
            }
        }
        server.tell("sound 20000")
        wait(for: [heard], timeout: 5)
        XCTAssertEqual(queue.sync { events }, 1)
        XCTAssertTrue(server.isClosed())
    }

    func testStoppingCanReleaseAnOwnerThatStopsTheSameMicrophone() throws {
        let server = try Server("record"), queue = queue
        weak var owner: PlatformMicrophone?
        let microphone = try devices().startMicrophone(uniqueID: nil, on: queue) { [token = PlatformBlockObservation { owner?.stop() }] _ in
            token.cancel()
        }
        owner = microphone
        let stopped = expectation(description: "stopped")
        queue.async {
            microphone.stop()
            stopped.fulfill()
        }
        wait(for: [stopped], timeout: 3)
        XCTAssertTrue(server.isClosed())
    }

    func testReleasingTheMicrophoneStopsItAndDropsWhatIsStillQueued() throws {
        let server = try Server("record")
        var events = 0
        var microphone: PlatformMicrophone? = try devices().startMicrophone(uniqueID: nil, on: queue) { _ in events += 1 }
        XCTAssertNotNil(microphone)
        queue.suspend()
        server.tell("sound 4")
        Thread.sleep(forTimeInterval: 0.3)
        microphone = nil
        queue.resume()
        XCTAssertEqual(queue.sync { events }, 0)
        XCTAssertTrue(server.isClosed())
    }

    func testARefusedMicrophoneIsDeniedOrUnavailable() throws {
        for (mode, refusal) in [("denied", PlatformMicrophoneError.denied), ("gone", .unavailable)] {
            let server = try Server(mode)
            XCTAssertThrowsError(try devices().startMicrophone(uniqueID: nil, on: queue) { _ in XCTFail("refused") }) {
                XCTAssertEqual($0 as? PlatformMicrophoneError, refusal)
            }
            withExtendedLifetime(server) {}
        }
    }

    func testAnUnknownMicrophoneIsNeverReplacedByTheDefault() throws {
        let server = try Server("record")
        XCTAssertThrowsError(try devices().startMicrophone(uniqueID: "hw:CARD=Nowhere,DEV=0", on: queue) { _ in }) {
            XCTAssertEqual($0 as? PlatformMicrophoneError, .unavailable)
        }
        withExtendedLifetime(server) {}
    }
}
#endif
