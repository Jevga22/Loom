@testable import LoomCore
import XCTest

final class OverlayOptionsTests: XCTestCase {
    func testOnlyANonemptyNameInstallsAHandler() {
        for value in [Value.null, .string("x"), .record([:]), .record(["then": .string("")])] {
            XCTAssertNil(LoomOverlayOptions(value).then)
        }
        XCTAssertEqual(LoomOverlayOptions(.record(["then": .string("land")])).then, "land")
    }

    func testARectangleNeedsFourFiniteNumbers() {
        XCTAssertEqual(LoomOverlayOptions.rect(.list([.int(1), .double(2.5), .int(3), .int(4)])), CGRect(x: 1, y: 2.5, width: 3, height: 4))
        XCTAssertNil(LoomOverlayOptions.rect(.list([.int(1), .int(2), .int(3)])))
        XCTAssertNil(LoomOverlayOptions.rect(.list([.int(1), .int(2), .int(3), .string("x")])))
        XCTAssertNil(LoomOverlayOptions.rect(.list([.int(1), .int(2), .int(3), .double(.nan)])))
        XCTAssertNil(LoomOverlayOptions.rect(.string("id")))
    }

    func testAFlightBendsAwayFromTheTargetAndAShortOneIsStraight() {
        let up = LoomParabola.points(from: CGPoint(x: 30, y: 270), to: CGPoint(x: 220, y: 60), elevation: 50)
        XCTAssertEqual(up.count, 10)
        XCTAssertEqual(up.first, CGPoint(x: 30, y: 270))
        XCTAssertEqual(up.last?.x ?? 0, 220, accuracy: 1e-9)
        XCTAssertEqual(up.last?.y ?? 0, 60, accuracy: 1e-9)
        XCTAssertGreaterThan(up[4].y, 270)
        let down = LoomParabola.points(from: CGPoint(x: 30, y: 60), to: CGPoint(x: 220, y: 270), elevation: 50)
        XCTAssertLessThan(down[3].y, 60)
        let short = LoomParabola.points(from: CGPoint(x: 10, y: 10), to: CGPoint(x: 14, y: 12), elevation: 50, count: 3)
        XCTAssertEqual(short, [CGPoint(x: 10, y: 10), CGPoint(x: 12, y: 11), CGPoint(x: 14, y: 12)])
        XCTAssertNotEqual(LoomParabola.points(from: .zero, to: CGPoint(x: 5, y: 0), elevation: 50, count: 3)[1].y, 0)
        XCTAssertNotEqual(LoomParabola.points(from: .zero, to: CGPoint(x: 0, y: 5), elevation: 50, count: 3)[1].y, 2.5)
    }
}
