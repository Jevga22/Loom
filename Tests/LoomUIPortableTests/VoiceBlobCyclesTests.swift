import LoomCore
@testable import LoomUI
import XCTest

final class VoiceBlobCyclesTests: XCTestCase {
    private let configs = LoomVoiceBlobConfig.backToFront(.list([.list([.double(0.5), .double(1)]), .list([.double(0.7), .double(0.8)]), .list([.int(0), .int(0)])]))
    private var random = LoomVoiceBlobRandom(seed: 7)

    private func wave() -> VoiceBlobCycles {
        var cycles = VoiceBlobCycles(configs[1])
        XCTAssertTrue(cycles.resize(to: CGSize(width: 100, height: 100)))
        return cycles
    }

    func testACycleRunsThroughEvenStepsToItsLastShape() throws {
        var cycles = wave()
        let run = try XCTUnwrap(cycles.start(at: 4, random: &random))
        let from = try XCTUnwrap(cycles.morph.from), to = try XCTUnwrap(cycles.morph.to)
        XCTAssertEqual(run.outlines.count, VoiceBlobCycles.segments + 1)
        XCTAssertEqual(run.outlines.first, LoomVoiceBlobGeometry.outline(from))
        XCTAssertEqual(run.outlines[2], LoomVoiceBlobGeometry.outline(LoomVoiceBlobGeometry.lerp(from, to, 0.5)))
        XCTAssertEqual(run.outlines.last, LoomVoiceBlobGeometry.outline(to))
        XCTAssertEqual(run.begin, 4)
        XCTAssertEqual(run.duration, 1 / 1.5, accuracy: 1e-9)
        XCTAssertFalse(run.continues)
    }

    func testTheNextCycleStartsWhereAndWhenTheLastOneEnds() throws {
        var cycles = wave()
        let first = try XCTUnwrap(cycles.start(at: 4, random: &random))
        cycles.hear(1)
        let second = try XCTUnwrap(cycles.finish(first.id, random: &random))
        XCTAssertEqual(second.begin, first.end)
        XCTAssertEqual(second.outlines.first, first.outlines.last)
        XCTAssertEqual(second.duration, 1 / 7, accuracy: 1e-9)
        XCTAssertTrue(second.continues)
        XCTAssertNil(cycles.finish(first.id, random: &random))
        XCTAssertNotNil(cycles.finish(second.id, random: &random))
    }

    func testARestartOrAStopEndsTheRunningCycle() throws {
        var cycles = wave()
        let first = try XCTUnwrap(cycles.start(at: 0, random: &random))
        let shown = try XCTUnwrap(cycles.morph.points(at: 0.2))
        let second = try XCTUnwrap(cycles.start(at: 0.2, random: &random))
        XCTAssertEqual(second.outlines.first, LoomVoiceBlobGeometry.outline(shown))
        XCTAssertNil(cycles.finish(first.id, random: &random))
        let resting = try XCTUnwrap(cycles.morph.points(at: 0.3))
        XCTAssertEqual(cycles.stop(at: 0.3), LoomVoiceBlobGeometry.outline(resting))
        XCTAssertNil(cycles.finish(second.id, random: &random))
    }

    func testCirclesHiddenWavesAndEmptyBoundsDoNotMorph() {
        for config in [configs[0], configs[2]] {
            var cycles = VoiceBlobCycles(config)
            _ = cycles.resize(to: CGSize(width: 100, height: 100))
            XCTAssertNil(cycles.start(at: 0, random: &random))
            XCTAssertNil(cycles.stop(at: 1))
        }
        var unsized = VoiceBlobCycles(configs[1])
        XCTAssertNil(unsized.start(at: 0, random: &random))
        XCTAssertFalse(unsized.resize(to: .zero))
    }
}
