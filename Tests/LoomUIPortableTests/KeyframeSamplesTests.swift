import LoomCore
import XCTest
@testable import LoomUI

final class KeyframeSamplesTests: XCTestCase {
    private let linear = (0.0, 0.0, 1.0, 1.0), easeIn = (0.42, 0.0, 1.0, 1.0)

    func testASweepTakesAStepForEveryFifteenDegrees() {
        let quarter = LoomKeyframeSamples.sweep([0, .pi / 2], times: nil) { _ in linear }
        XCTAssertEqual(quarter.count, 7)
        for (index, sample) in quarter.enumerated() {
            XCTAssertEqual(sample.angle, .pi / 12 * Double(index), accuracy: 1e-12)
            XCTAssertEqual(sample.time, Double(index) / 6, accuracy: 1e-12)
        }
        XCTAssertEqual(LoomKeyframeSamples.sweep([0, 100], times: nil) { _ in linear }.count, 49)
        XCTAssertEqual(LoomKeyframeSamples.sweep([1, 1], times: nil) { _ in linear }.count, 2)
        XCTAssertEqual(LoomKeyframeSamples.sweep([1, 1], times: nil) { _ in easeIn }.count, 9)
    }

    func testASweepKeepsItsKeyTimesAndEasesEachPart() {
        let samples = LoomKeyframeSamples.sweep([0, 0.1, -0.1], times: [0, 0.8, 1]) { $0 == 0 ? easeIn : linear }
        XCTAssertEqual(samples.map(\.time).last, 1)
        XCTAssertEqual(samples[8].angle, 0.1, accuracy: 1e-9)
        XCTAssertEqual(samples[8].time, 0.8, accuracy: 1e-12)
        XCTAssertLessThan(samples[4].angle, 0.05)
        XCTAssertEqual(samples.count, 10)
        XCTAssertEqual(LoomKeyframeSamples.sweep([0, 0.1, 0.2], times: [0, 1]) { _ in linear }.map(\.time), [0, 0.5, 1])
    }

    func testARevealCountsCharactersInAtMostAFewHundredSteps() {
        XCTAssertEqual(LoomRevealSteps.counts(from: 0, to: 4, total: 10), [0, 1, 2, 3, 4])
        XCTAssertEqual(LoomRevealSteps.counts(from: 12, to: 7.6, total: 10), [10, 9, 8])
        XCTAssertEqual(LoomRevealSteps.counts(from: nil, to: -3, total: 10), [0])
        let long = LoomRevealSteps.counts(from: 0, to: 2000, total: 1000)
        XCTAssertEqual(long[1], 3)
        XCTAssertEqual(long.last, 1000)
        XCTAssertEqual(long.count, 335)
    }
}
