import XCTest
import LoomCore
@testable import LoomUI

final class ShaderClockTests: XCTestCase {
    func testAnchorLinearAndTimedProgress() throws {
        let linear = try XCTUnwrap(LoomShaderClock(.record(["since": .double(100), "from": .double(2.5)]))?.anchor)
        XCTAssertEqual(linear.time(at: 99), 2.5, accuracy: 1e-9)
        XCTAssertEqual(linear.time(at: 103), 5.5, accuracy: 1e-9)

        XCTAssertNil(LoomShaderClock(.record(["since": .double(0)]))?.anchor)
        XCTAssertNil(LoomShaderClock(.record(["since": .double(-5)]))?.anchor)

        let timed = try XCTUnwrap(LoomShaderClock(.record([
            "since": .double(10),
            "from": .double(1),
            "to": .double(5),
            "duration": .double(2),
            "curve": .string("linear"),
        ]))?.anchor)
        XCTAssertEqual(timed.time(at: 10), 1, accuracy: 1e-9)
        XCTAssertEqual(timed.time(at: 11), 3, accuracy: 1e-9)
        XCTAssertEqual(timed.time(at: 12), 5, accuracy: 1e-9)
        XCTAssertEqual(timed.time(at: 15), 8, accuracy: 1e-9)
    }

    func testRateClampingAndBoostDecay() throws {
        let clamped = try XCTUnwrap(LoomShaderClock(.record(["speed": .double(250), "boost": .double(-500)])))
        XCTAssertEqual(clamped.speed, 100)
        XCTAssertEqual(clamped.boost, -100)
        XCTAssertEqual(clamped.rate(sinceKick: nil), 100)

        let boosted = try XCTUnwrap(LoomShaderClock(.record([
            "speed": .double(2),
            "boost": .double(3),
            "boostDuration": .double(4),
            "boostCurve": .string("linear"),
            "key": .int(1),
        ])))
        XCTAssertEqual(boosted.rate(sinceKick: 0), 8, accuracy: 1e-9)
        XCTAssertEqual(boosted.rate(sinceKick: 2), 5, accuracy: 1e-9)
        XCTAssertEqual(boosted.rate(sinceKick: 4), 2, accuracy: 1e-9)
    }

    func testClockStateAdvancesAndClampsLargeStep() throws {
        let first = try XCTUnwrap(LoomShaderClock(.record(["speed": .double(2), "key": .int(1)])))
        let state = LoomShaderClockState.make(first, view: nil, now: 10)
        XCTAssertEqual(state.advance(to: 10), 0, accuracy: 1e-9)
        XCTAssertEqual(state.advance(to: 10.05), 0.1, accuracy: 1e-9)
        XCTAssertEqual(state.advance(to: 12.0), 0.3, accuracy: 1e-9)
        XCTAssertEqual(state.advance(to: 11.0), 0.3, accuracy: 1e-9)
    }
}
