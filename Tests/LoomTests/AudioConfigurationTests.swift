@testable import LoomAudio
import LoomCore
import XCTest

final class AudioConfigurationTests: XCTestCase {
    private func configuration(_ value: Value, trust: LoomTrust = .app) -> LoomAudioConfiguration {
        LoomAudioConfiguration(value, limits: LoomAudioTrustLimits(trust))
    }

    private func expect(_ volumes: LoomAudioVolumes, _ master: Float, _ music: Float, _ effects: Float, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertEqual(volumes.master, master, file: file, line: line)
        XCTAssertEqual(volumes.music, music, file: file, line: line)
        XCTAssertEqual(volumes.effects, effects, file: file, line: line)
    }

    func testTrustSetsVoicesVolumeEmittersAndMusic() {
        let untrusted = LoomAudioTrustLimits(.untrusted), user = LoomAudioTrustLimits(.user), app = LoomAudioTrustLimits(.app)
        XCTAssertEqual([untrusted.voices, user.voices, app.voices], [4, 16, 32])
        XCTAssertEqual([untrusted.volume, user.volume, app.volume], [0.5, 1, 1])
        XCTAssertEqual([untrusted.emitters, user.emitters, app.emitters], [8, 64, 256])
        XCTAssertEqual([untrusted.allowsMusic, user.allowsMusic, app.allowsMusic], [false, true, true])
    }

    func testMissingConfigurationUsesDefaults() {
        for value: Value in [.null, [:], "loud", 3] {
            let parsed = configuration(value)
            expect(parsed.volumes, 1, 1, 1)
            XCTAssertEqual(parsed.voices, 32)
            XCTAssertNil(parsed.range)
            XCTAssertEqual(parsed.rolloff, 1)
            XCTAssertFalse(parsed.hrtf)
            XCTAssertFalse(parsed.paused)
            XCTAssertEqual(parsed.listener, "")
            XCTAssertNil(parsed.music)
            XCTAssertTrue(parsed.loopMusic)
            XCTAssertEqual(parsed.crossfade, 1)
        }
        XCTAssertEqual(configuration(.null, trust: .untrusted).voices, 4)
        XCTAssertEqual(configuration(.null, trust: .user).voices, 16)
    }

    func testEveryFieldIsRead() {
        let parsed = configuration([
            "volume": 0.5, "musicVolume": "0.25", "effectsVolume": 0, "voices": 12, "range": 500, "rolloff": 1.5, "spatial": "hrtf",
            "paused": true, "listener": "hero", "music": "builtin:music1", "loopMusic": false, "crossfade": 2.5
        ])
        expect(parsed.volumes, 0.5, 0.25, 0)
        XCTAssertEqual(parsed.voices, 12)
        XCTAssertEqual(parsed.range, 500)
        XCTAssertEqual(parsed.rolloff, 1.5)
        XCTAssertTrue(parsed.hrtf)
        XCTAssertTrue(parsed.paused)
        XCTAssertEqual(parsed.listener, "hero")
        XCTAssertEqual(parsed.music, "builtin:music1")
        XCTAssertFalse(parsed.loopMusic)
        XCTAssertEqual(parsed.crossfade, 2.5)
    }

    func testNumbersOutsideTheirLimitsAreClamped() {
        let high = configuration(["volume": 7, "musicVolume": 1.01, "effectsVolume": 1e30, "voices": 1e30, "range": 1e30, "rolloff": 9, "crossfade": 31])
        expect(high.volumes, 1, 1, 1)
        XCTAssertEqual(high.voices, 32)
        XCTAssertEqual(high.range, 1e30)
        XCTAssertEqual(high.rolloff, 8)
        XCTAssertEqual(high.crossfade, 30)

        let low = configuration(["volume": -1, "musicVolume": -0.01, "effectsVolume": -1e30, "voices": -4, "range": -500, "rolloff": -2, "crossfade": -1])
        expect(low.volumes, 0, 0, 0)
        XCTAssertEqual(low.voices, 1)
        XCTAssertEqual(low.range, 0)
        XCTAssertEqual(low.rolloff, 0)
        XCTAssertEqual(low.crossfade, 0)

        XCTAssertEqual(configuration(["voices": 2.9]).voices, 2)
        XCTAssertEqual(configuration(["voices": 0]).voices, 1)
        XCTAssertEqual(configuration(["voices": 9], trust: .untrusted).voices, 4)
        XCTAssertEqual(configuration(["voices": 3], trust: .untrusted).voices, 3)
        XCTAssertEqual(configuration(["voices": 40], trust: .user).voices, 16)
    }

    func testNumbersThatAreNotFiniteFallBackToDefaults() {
        for bad: Value in [.double(.nan), .double(.infinity), .double(-.infinity), "nan", "loud", 1e39, .null, []] {
            let parsed = configuration(["volume": bad, "musicVolume": bad, "effectsVolume": bad, "voices": bad, "range": bad, "rolloff": bad, "crossfade": bad])
            XCTAssertEqual(parsed, configuration(.null), "\(bad)")
        }
    }

    func testMusicIsDeclaredEvenWhenItsNameIsNotText() {
        XCTAssertNil(configuration(["volume": 1]).music)
        XCTAssertEqual(configuration(["music": ""]).music, "")
        XCTAssertEqual(configuration(["music": .null]).music, "")
        XCTAssertEqual(configuration(["music": 5]).music, "")
        XCTAssertFalse(configuration(["loopMusic": .null]).loopMusic)
        XCTAssertFalse(configuration(["loopMusic": 0]).loopMusic)
        XCTAssertTrue(configuration(["loopMusic": 1]).loopMusic)
        XCTAssertFalse(configuration(["spatial": "panning"]).hrtf)
        XCTAssertEqual(configuration(["listener": 5]).listener, "")
    }

    func testOverridesScaleTheDeclaredVolumes() {
        var overrides = LoomAudioVolumes()
        expect(overrides, 1, 1, 1)
        XCTAssertTrue(overrides.set("master", to: 0.5))
        XCTAssertTrue(overrides.set("music", to: 4))
        XCTAssertTrue(overrides.set("effects", to: -4))
        expect(overrides, 0.5, 1, 0)

        let declared = configuration(["volume": 0.5, "musicVolume": 0.25, "effectsVolume": 0.75]).volumes
        expect(declared.scaled(by: LoomAudioVolumes()), 0.5, 0.25, 0.75)
        expect(declared.scaled(by: overrides), 0.25, 0.25, 0)
        expect(declared, 0.5, 0.25, 0.75)

        XCTAssertTrue(overrides.set("effects", to: 0.5))
        expect(declared.scaled(by: overrides), 0.25, 0.25, 0.375)
        XCTAssertFalse(overrides.set("ambience", to: 0.1))
        XCTAssertFalse(overrides.set("", to: 0.1))
        expect(overrides, 0.5, 1, 0.5)
    }
}
