@testable import LoomAudio
import LoomSIMD
import XCTest

final class AudioPlacementTests: XCTestCase {
    private func placement(pan: Float = 0, _ offset: SIMD3<Float>?, range: Float = 400, rolloff: Float = 1) -> LoomAudioPlacement {
        LoomAudioPlacement(pan: pan, offset: offset, range: range, rolloff: rolloff)
    }

    private func expect(_ point: SIMD3<Float>, _ x: Float, _ y: Float, _ z: Float, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertEqual(point.x, x, accuracy: 1e-4, file: file, line: line)
        XCTAssertEqual(point.y, y, accuracy: 1e-4, file: file, line: line)
        XCTAssertEqual(point.z, z, accuracy: 1e-4, file: file, line: line)
    }

    func testSoundWithoutAPositionOrARangeKeepsItsPanAndFullVolume() {
        for placed in [placement(pan: -0.3, nil), placement(pan: -0.3, SIMD3(90, 0, 0), range: 0), placement(pan: -0.3, SIMD3(90, 0, 0), range: -5),
                       placement(pan: -0.3, SIMD3(90, 0, 0), range: .nan)] {
            XCTAssertEqual(placed.pan, -0.3)
            XCTAssertEqual(placed.attenuation, 1)
        }
    }

    func testHorizontalOffsetPansAndDistanceAttenuates() {
        let quarter = placement(SIMD3(100, 0, 0))
        XCTAssertEqual(quarter.pan, 0.5)
        XCTAssertEqual(quarter.attenuation, 0.84375)

        let left = placement(pan: 0.25, SIMD3(-100, 0, 0))
        XCTAssertEqual(left.pan, -0.25)
        XCTAssertEqual(left.attenuation, 0.84375)

        let above = placement(pan: 0.25, SIMD3(0, 200, 0))
        XCTAssertEqual(above.pan, 0.25)
        XCTAssertEqual(above.attenuation, 0.5)

        let diagonal = placement(SIMD3(30, 40, 0), range: 100)
        XCTAssertEqual(diagonal.pan, 0.6, accuracy: 1e-6)
        XCTAssertEqual(diagonal.attenuation, 0.5, accuracy: 1e-6)

        let deep = placement(SIMD3(0, 0, 900))
        XCTAssertEqual(deep.pan, 0)
        XCTAssertEqual(deep.attenuation, 1)
    }

    func testPanStopsAtTheSidesAndVolumeAtTheRange() {
        XCTAssertEqual(placement(SIMD3(200, 0, 0)).pan, 1)
        XCTAssertEqual(placement(SIMD3(200, 0, 0)).attenuation, 0.5)
        XCTAssertEqual(placement(pan: 0.9, SIMD3(100, 0, 0)).pan, 1)
        XCTAssertEqual(placement(SIMD3(-400, 0, 0)).pan, -1)
        XCTAssertEqual(placement(SIMD3(-400, 0, 0)).attenuation, 0)
        XCTAssertEqual(placement(SIMD3(0, 5000, 0)).attenuation, 0)
        XCTAssertEqual(placement(SIMD3(.infinity, 0, 0)), placement(SIMD3(5000, 0, 0)))
    }

    func testRolloffBendsTheCurveAndIgnoresZeroOrLess() {
        let halfway = SIMD3<Float>(0, 200, 0)
        XCTAssertEqual(placement(halfway, rolloff: 2).attenuation, 0.25, accuracy: 1e-6)
        XCTAssertEqual(placement(halfway, rolloff: 0.5).attenuation, 0.70710678, accuracy: 1e-6)
        XCTAssertEqual(placement(halfway, rolloff: 0).attenuation, 0.5)
        XCTAssertEqual(placement(halfway, rolloff: -1).attenuation, 0.5)
        XCTAssertEqual(placement(halfway, rolloff: .nan).attenuation, 0.5)
    }

    func testUnknownPositionStaysNaN() {
        let sideways = placement(SIMD3(.nan, 0, 0))
        XCTAssertTrue(sideways.pan.isNaN)
        XCTAssertTrue(sideways.attenuation.isNaN)
        let vertical = placement(pan: 0.25, SIMD3(0, .nan, 0))
        XCTAssertEqual(vertical.pan, 0.25)
        XCTAssertTrue(vertical.attenuation.isNaN)
    }

    func testPanTurnsAroundTheListener() {
        func point(_ pan: Float, forward: SIMD3<Float> = SIMD3(0, 0, -1), up: SIMD3<Float> = SIMD3(0, 1, 0)) -> SIMD3<Float> {
            placement(pan: pan, nil).point(around: SIMD3(10, 20, 30), forward: forward, up: up)
        }
        expect(point(0), 10, 20, 29)
        expect(point(1), 11, 20, 30)
        expect(point(-1), 9, 20, 30)
        expect(point(0.5), 10.7071, 20, 29.2929)
        expect(point(0, forward: SIMD3(0, 0, 4)), 10, 20, 31)
        expect(point(1, forward: SIMD3(0, 0, 4)), 9, 20, 30)
        expect(point(1, forward: SIMD3(1, 0, 0), up: SIMD3(0, 0, 3)), 10, 19, 30)
    }
}
