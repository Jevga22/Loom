@testable import LoomAudio
import LoomCore
import AVFoundation
import CLoomBridge
import LoomCompiler
import LoomUI
import QuartzCore
import XCTest

final class SoundCardTests: XCTestCase {
    private let room = SoundRoom()
    private var places = SoundRoom.places
    private var session: UInt64 = 0
    private let engine = #"Rect().frame(width: 240, height: 160).sound("builtin:engine", loop: true)"#

    override func setUpWithError() throws {
        SoundCard.shared = nil
        LoomAudio.install()
        let answer = LoomStandardLibrary.scopedPluginQueries["audio.source"]
        LoomStandardLibrary.scopedPluginQueries["audio.source"] = { [weak self] args, view in
            if let session = args.first?.asInt { self?.session = UInt64(session) }
            return answer?(args, view) ?? .null
        }
        _ = loom_mixer_sources(&places, places.count)
        try room.engine.enableManualRenderingMode(.offline, format: SoundRoom.stereo, maximumFrameCount: 4096)
    }

    override func tearDown() { LoomAudio.install() }

    private func show(_ source: String) throws -> LoomView {
        let view = LoomView(document: try LoomCompiler.compile(source), frame: CGRect(x: 0, y: 0, width: 240, height: 160), trust: .app)
        view.updateNow()
        return view
    }

    private func levels(_ seconds: Double = 0.3) throws -> (mix: [Float], room: [Float]) {
        let block = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: SoundRoom.stereo, frameCapacity: 480))
        var heard: (mix: [Float], room: [Float]) = ([0, 0], [0, 0]), mix = [Float](repeating: 0, count: 960)
        for _ in 0..<Int(seconds * 100) {
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01))
            _ = loom_page_audio(session, false, true, true)
            _ = loom_mixer_render(0, &mix, mix.count)
            for (index, sample) in mix.enumerated() { heard.mix[index % 2] += sample * sample }
            let count = loom_mixer_sources(&places, places.count)
            guard #available(macOS 10.15, *), count > 1 else { continue }
            room.place(places.prefix((count - 1) * 3))
            guard try room.engine.renderOffline(480, to: block) == .success, let sides = block.floatChannelData else { continue }
            for side in 0..<2 {
                for frame in 0..<Int(block.frameLength) { heard.room[side] += sides[side][frame] * sides[side][frame] }
            }
        }
        return heard
    }

    func testAnActionPlaysASoundInTheMix() throws {
        let view = try show("""
        import audio
        on hit() { audio.play("builtin:coin") }
        Rect().frame(width: 240, height: 160)
        """)
        XCTAssertEqual(try levels(0.1).mix, [0, 0])
        XCTAssertTrue(view.handle("hit"))
        let heard = try levels()
        XCTAssertGreaterThan(heard.mix[0], 0.1)
        XCTAssertEqual(heard.room, [0, 0])
    }

    func testABinauralSoundComesFromItsSideThroughTheNodeOfApple() throws {
        guard #available(macOS 10.15, *) else { return }
        for x in [-8, 8] {
            try autoreleasepool {
                let view = try show("""
                Scene3D(camera: .perspective(position: [0, 0, 1], target: [0, 0, 0])) {
                    Mesh(.box).position([\(x), 0, 0]).sound("builtin:coin", loop: true)
                }.frame(width: 240, height: 160).audio(spatial: "hrtf")
                """)
                let heard = try levels()
                let (near, far) = x < 0 ? (heard.room[0], heard.room[1]) : (heard.room[1], heard.room[0])
                XCTAssertEqual(heard.mix, [0, 0])
                XCTAssertGreaterThan(near, far * 1.5)
                XCTAssertGreaterThan(far, 0)
                withExtendedLifetime(view) {}
            }
            _ = try levels(0.1)
            XCTAssertEqual(try levels(0.1).room, [0, 0])
        }
    }

    func testThePageDoesNotWaitForTheCard() throws {
        let card = SoundCard()
        SoundCard.shared = card
        defer { SoundCard.shared = nil }
        let view = try show("""
        import audio
        on hit() { audio.play("builtin:coin") }
        Rect().frame(width: 240, height: 160).sound("builtin:engine", loop: true).audio(volume: 0)
        """)
        var longest = 0.0
        func timed(_ work: () -> Void) -> Double {
            let began = CACurrentMediaTime()
            work()
            let passed = CACurrentMediaTime() - began
            longest = max(longest, passed)
            return passed
        }
        func waitForTheCard() -> Bool {
            let end = CACurrentMediaTime() + 3, isRunning = DispatchSemaphore(value: 0)
            while CACurrentMediaTime() < end {
                _ = timed {
                    card.queue.async { if card.output?.isRunning == true { isRunning.signal() } }
                    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.002))
                }
                if isRunning.wait(timeout: .now()) == .success { return true }
            }
            return false
        }
        XCTAssertTrue(view.handle("hit"))
        guard waitForTheCard() else { throw XCTSkip("no audio output on this machine") }
        card.queue.sync { card.output?.stopHardware() }
        longest = 0
        var isHandled = false
        XCTAssertLessThan(timed { isHandled = view.handle("hit") }, 0.025)
        XCTAssertTrue(isHandled)
        XCTAssertTrue(waitForTheCard())
        XCTAssertLessThan(longest, 0.1)
    }

    func testASoundStopsWhenItsPageIsReplacedOrClosed() throws {
        let quiet = try LoomCompiler.compile("Text(\"Quiet\")")
        for closes in [false, true] {
            var view: LoomView? = try autoreleasepool { try show(engine) }
            XCTAssertGreaterThan(try levels().mix[0], 0)
            autoreleasepool {
                if closes { view = nil } else { view?.update(context: LoomUIContext(theme: .light, localize: { $0 }), document: quiet) }
            }
            _ = try levels(0.1)
            XCTAssertEqual(try levels().mix, [0, 0], "\(closes)")
        }
    }

    @available(macOS 14.0, *)
    func testDirectMacPagePlaysAudioAndStopsWhenClosed() throws {
        let doc = try LoomCompiler.compile("""
        import audio
        on hit() { audio.play("builtin:coin") }
        Rect().frame(width: 240, height: 160).sound("builtin:engine", loop: true).audio(range: 240)
        """)
        let context = LoomUIContext(theme: .light, localize: { $0 })
        let app = LoomApplicationPage(id: "audio-direct", document: doc, context: context, initialState: [:],
                                      frame: CGRect(x: 0, y: 0, width: 240, height: 160), trust: .app)
        XCTAssertNil(app.view)
        XCTAssertTrue(app.platformView is LoomMacPageView)
        app.startSources()
        app.platformView.updateNow()
        XCTAssertGreaterThan(try levels().mix[0], 0.01)
        XCTAssertTrue(app.handle("hit"))
        app.page?.close()
        _ = try levels(0.1)
        XCTAssertEqual(try levels().mix, [0, 0])
    }
}
