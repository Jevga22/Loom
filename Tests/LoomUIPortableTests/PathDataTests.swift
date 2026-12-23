import Foundation
import LoomCore
import XCTest

private final class Recorder: LoomPathSink {
    var steps: [String] = []
    var points: [CGPoint] = []

    func pathMove(_ point: CGPoint) { add("M", point) }
    func pathLine(_ point: CGPoint) { add("L", point) }
    func pathCurve(_ point: CGPoint, control1: CGPoint, control2: CGPoint) { add("C", control1, control2, point) }
    func pathQuad(_ point: CGPoint, control: CGPoint) { add("Q", control, point) }
    func pathClose() { add("Z") }

    private func add(_ step: String, _ added: CGPoint...) {
        steps.append(step)
        points += added
    }
}

final class PathDataTests: XCTestCase {
    private func parse(_ data: String) -> Recorder? {
        let recorder = Recorder()
        return LoomPathData.parse(data, into: recorder) ? recorder : nil
    }

    func testRelativeAndShorthandCommandsResolveToAbsolutePoints() throws {
        let path = try XCTUnwrap(parse("m1 1 h4 v4 c0 1 1 1 1 0 s2 2 3 3 q1 1 2 0 t2 0 z l1 0"))
        XCTAssertEqual(path.steps.joined(), "MLLCCQQZML")
        XCTAssertEqual(path.points, [
            CGPoint(x: 1, y: 1), CGPoint(x: 5, y: 1), CGPoint(x: 5, y: 5),
            CGPoint(x: 5, y: 6), CGPoint(x: 6, y: 6), CGPoint(x: 6, y: 5),
            CGPoint(x: 6, y: 4), CGPoint(x: 8, y: 7), CGPoint(x: 9, y: 8),
            CGPoint(x: 10, y: 9), CGPoint(x: 11, y: 8),
            CGPoint(x: 12, y: 7), CGPoint(x: 13, y: 8),
            CGPoint(x: 1, y: 1), CGPoint(x: 2, y: 1)
        ])
    }

    func testArcsEndExactlyOnTheirPoint() throws {
        let half = try XCTUnwrap(parse("M0 0 A10 10 0 0 1 20 0"))
        XCTAssertEqual(half.steps.joined(), "MCC")
        XCTAssertEqual(half.points.last, CGPoint(x: 20, y: 0))
        XCTAssertEqual(Double(half.points[3].x), 10, accuracy: 1e-9)
        XCTAssertEqual(Double(half.points[3].y), -10, accuracy: 1e-9)
        XCTAssertEqual(try XCTUnwrap(parse("M0 0 A0 5 0 0 1 9 9")).steps.joined(), "ML")
    }

    func testBrokenDataIsRefused() {
        for data in ["", "L10 10", "M0 0 Z 5", "M0 0 A10 10 0 2 1 20 0", "M0 0 L", "5 5", "M0 0 X3"] {
            XCTAssertNil(parse(data), data)
        }
        XCTAssertNil(parse("M0 0" + String(repeating: " L1 1", count: 14_000)))
    }
}
