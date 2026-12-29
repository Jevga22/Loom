import XCTest
@testable import LoomCoreAnimation

final class FramePacingModeTests: XCTestCase {
    func testModeParsing() {
        XCTAssertEqual(LoomFrameRateMode(setting: "auto"), .auto)
        XCTAssertEqual(LoomFrameRateMode(setting: "AUTO"), .auto)
        XCTAssertEqual(LoomFrameRateMode(setting: "native"), .native)
        XCTAssertEqual(LoomFrameRateMode(setting: "MAX"), .native)
        XCTAssertEqual(LoomFrameRateMode(setting: "120"), .native)
        XCTAssertEqual(LoomFrameRateMode(setting: "144"), .native)
        XCTAssertEqual(LoomFrameRateMode(setting: "60"), .fixed(60))
        XCTAssertNil(LoomFrameRateMode(setting: "0"))
        XCTAssertNil(LoomFrameRateMode(setting: "-30"))
        XCTAssertNil(LoomFrameRateMode(setting: "fast"))
        XCTAssertNil(LoomFrameRateMode(setting: nil))
    }

    func testSampleDefaults() {
        let sample = LoomFrameSample(timestamp: 1.0, target: 1.016, start: 1.001, end: 1.008, nativeRate: 60, divisor: 1)
        XCTAssertEqual(sample.reason, "none")
        XCTAssertEqual(sample.missedFrames, 0)
        XCTAssertEqual(sample.overrunFrames, 0)
        XCTAssertEqual(sample.overdueFrames, 0)
        XCTAssertEqual(sample.hotFrames, 0)
        XCTAssertFalse(sample.paced)
        XCTAssertFalse(sample.capped)
    }

    func testNonFiniteAndExtremeRatesDoNotTrap() {
        XCTAssertNil(LoomFrameRateMode(setting: "inf"))
        XCTAssertNil(LoomFrameRateMode(setting: "nan"))
        XCTAssertEqual(LoomFrameRateMode(setting: "1e-20"), .fixed(1e-20))
        XCTAssertEqual(LoomFrameRateMode(setting: "1e-320"), .fixed(1e-320))
    }
}
