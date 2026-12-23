import XCTest
@testable import LoomUI

final class ImageOrientationTransformTests: XCTestCase {
    private func apply(_ t: (a: Double, b: Double, c: Double, d: Double, tx: Double, ty: Double), x: Double, y: Double) -> (Double, Double) {
        (t.a * x + t.c * y + t.tx, t.b * x + t.d * y + t.ty)
    }

    func testAllEightInverseOrientationTransforms() {
        let w = 10.0, h = 4.0
        let expected: [(UInt32, Bool, (Double, Double), (Double, Double), (Double, Double))] = [
            (1, false, (0, 0), (w, 0), (0, h)),
            (2, false, (w, 0), (0, 0), (w, h)),
            (3, false, (w, h), (0, h), (w, 0)),
            (4, false, (0, h), (w, h), (0, 0)),
            (5, true, (h, w), (h, 0), (0, w)),
            (6, true, (h, 0), (h, w), (0, 0)),
            (7, true, (0, 0), (0, w), (h, 0)),
            (8, true, (0, w), (0, 0), (h, w)),
        ]
        for (raw, swaps, origin, unitX, unitY) in expected {
            let t = LoomImageTransform.inverseOrientationTransform(rawValue: raw, width: w, height: h)
            let corners = [
                apply(t, x: 0, y: 0),
                apply(t, x: w, y: 0),
                apply(t, x: 0, y: h),
                apply(t, x: w, y: h),
            ]
            let minX = corners.map(\.0).min() ?? 0
            let minY = corners.map(\.1).min() ?? 0
            let maxX = corners.map(\.0).max() ?? 0
            let maxY = corners.map(\.1).max() ?? 0
            XCTAssertEqual(maxX - minX, swaps ? h : w, accuracy: 1e-9, "width raw \(raw)")
            XCTAssertEqual(maxY - minY, swaps ? w : h, accuracy: 1e-9, "height raw \(raw)")
            let p0 = (corners[0].0 - minX, corners[0].1 - minY)
            let px = (corners[1].0 - minX, corners[1].1 - minY)
            let py = (corners[2].0 - minX, corners[2].1 - minY)
            XCTAssertEqual(p0.0, origin.0, accuracy: 1e-9, "origin x raw \(raw)")
            XCTAssertEqual(p0.1, origin.1, accuracy: 1e-9, "origin y raw \(raw)")
            XCTAssertEqual(px.0, unitX.0, accuracy: 1e-9, "unitX x raw \(raw)")
            XCTAssertEqual(px.1, unitX.1, accuracy: 1e-9, "unitX y raw \(raw)")
            XCTAssertEqual(py.0, unitY.0, accuracy: 1e-9, "unitY x raw \(raw)")
            XCTAssertEqual(py.1, unitY.1, accuracy: 1e-9, "unitY y raw \(raw)")

            let outW = swaps ? h : w
            let outH = swaps ? w : h
            let invCorners = [
                apply(t, x: 0, y: 0),
                apply(t, x: outW, y: 0),
                apply(t, x: 0, y: outH),
                apply(t, x: outW, y: outH),
            ]
            XCTAssertEqual(invCorners.map(\.0).min() ?? -1, 0, accuracy: 1e-9, "inv minX raw \(raw)")
            XCTAssertEqual(invCorners.map(\.1).min() ?? -1, 0, accuracy: 1e-9, "inv minY raw \(raw)")
            XCTAssertEqual(invCorners.map(\.0).max() ?? -1, w, accuracy: 1e-9, "inv maxX raw \(raw)")
            XCTAssertEqual(invCorners.map(\.1).max() ?? -1, h, accuracy: 1e-9, "inv maxY raw \(raw)")
        }
    }

    func testUnknownRawValueReturnsIdentity() {
        let t = LoomImageTransform.inverseOrientationTransform(rawValue: 99, width: 10, height: 4)
        XCTAssertEqual(t.a, 1)
        XCTAssertEqual(t.b, 0)
        XCTAssertEqual(t.c, 0)
        XCTAssertEqual(t.d, 1)
        XCTAssertEqual(t.tx, 0)
        XCTAssertEqual(t.ty, 0)
    }
}
