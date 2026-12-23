import LoomCore
import XCTest
@testable import LoomUI

private final class StubLayer: LoomSampledLayer {
    var frame = CGRect.zero
    var bounds = CGRect.zero
    var isHidden = false
    var opacity: Float = 0.5 { didSet { writes += 1 } }
    var contents: Any? { didSet { writes += 1 } }
    var x = 0.0
    var y = 0.0
    var writes = 0
    var removed = false

    func removeFromSuperlayer() { removed = true }

    func setTranslation(_ value: Double, vertical: Bool) {
        if vertical { y = value } else { x = value }
        writes += 1
    }
}

final class SampledTrackTests: XCTestCase {
    private typealias Track = LoomSampledKeyframeTrack<StubLayer>

    private let keyframes = LoomKeyframes(values: [:], duration: 1, repeatCount: 1, autoreverse: false, delay: 0, timing: .named("linear"))

    private func channel(_ name: String, _ values: [Double]) -> Track.Channel {
        .init(name: name, track: LoomKeyframeTrack(values, in: keyframes))
    }

    func testWritesOnlyChangedValuesAndFinishesAtTheEnd() {
        let layer = StubLayer()
        let track = Track(layer: layer, start: 10, keyframes: keyframes, channels: [channel("opacity", [0, 1]), channel("x", [4, 8]), channel("y", [6, 6])], frameKeys: [], frames: [])
        XCTAssertTrue(track.writesOpacity && track.writesTransform && !track.writesText)
        track.apply(at: 10.5, timeline: nil, force: false)
        XCTAssertEqual(layer.opacity, 0.5)
        XCTAssertEqual(layer.x, 6)
        XCTAssertEqual(layer.y, 6)
        XCTAssertEqual(layer.writes, 3)
        track.apply(at: 10.5, timeline: nil, force: false)
        XCTAssertEqual(layer.writes, 3)
        track.apply(at: 10.75, timeline: nil, force: false)
        XCTAssertEqual(layer.x, 7)
        XCTAssertEqual(layer.writes, 5)
        track.apply(at: 10.75, timeline: nil, force: true)
        XCTAssertEqual(layer.writes, 8)
        XCTAssertFalse(track.finished)
        track.apply(at: 11, timeline: nil, force: true)
        XCTAssertTrue(track.finished)
        XCTAssertEqual(layer.writes, 8)
    }

    func testFramesFollowTheirKeysAndNullClearsTheContents() {
        let layer = StubLayer()
        let track = Track(layer: layer, start: 0, keyframes: keyframes, channels: [], frameKeys: [0, 0.2, 0.6, 1], frames: ["a", NSNull(), "c"])
        track.apply(at: 0.1, timeline: nil, force: false)
        XCTAssertEqual(layer.contents as? String, "a")
        track.apply(at: 0.2, timeline: nil, force: false)
        XCTAssertNil(layer.contents)
        track.apply(at: 0.5, timeline: nil, force: false)
        XCTAssertEqual(layer.writes, 2)
        track.apply(at: 0.9, timeline: nil, force: false)
        XCTAssertEqual(layer.contents as? String, "c")
    }

    func testCopiesTakeTheirOwnOffsetsFadesAndFrames() {
        let layer = StubLayer(), head = StubLayer(), copy = StubLayer()
        let track = Track(layer: layer, start: 0, keyframes: keyframes, channels: [channel("opacity", [0, 1]), channel("y", [0, 10])], frameKeys: [0, 1], frames: ["head"])
        track.group = .init(head: head, copies: [copy], frames: ["copy"], offsets: [channel("copy", [0, -20])], fades: [channel("copy", [1, 0])])
        track.apply(at: 0.25, timeline: nil, force: false)
        XCTAssertEqual(layer.opacity, 1)
        XCTAssertEqual(layer.y, 2.5)
        XCTAssertNil(layer.contents)
        XCTAssertEqual(head.opacity, 0.25)
        XCTAssertEqual(head.contents as? String, "head")
        XCTAssertEqual(copy.y, -5)
        XCTAssertEqual(copy.opacity, 0.75)
        XCTAssertEqual(copy.contents as? String, "copy")
        track.group?.remove()
        XCTAssertTrue(head.removed && copy.removed)
    }
}
