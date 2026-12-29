import XCTest
import LoomCore
@testable import LoomUI

final class KeyframeGeometryMathTests: XCTestCase {
    func testFoldsOffsetChecksMatchingMatrixCount() {
        var k = LoomKeyframes(values: ["x": [0, 10], "y": [0]], duration: 1, repeatCount: 1, autoreverse: false, delay: 0, timing: .named("linear"))
        k.lists["matrix"] = [.list([]), .list([])]
        XCTAssertTrue(LoomKeyframeGeometryMath.foldsOffset(k, "x"))
        XCTAssertFalse(LoomKeyframeGeometryMath.foldsOffset(k, "y"))
        XCTAssertFalse(LoomKeyframeGeometryMath.foldsOffset(k, "scale"))
    }

    func testMaskRectsStandardizesAndHandlesMalformedEntries() {
        var k = LoomKeyframes(values: [:], duration: 1, repeatCount: 1, autoreverse: false, delay: 0, timing: .named("linear"))
        k.lists["maskRect"] = [.list([.double(10), .double(20), .double(-5), .double(30)]), .list([.double(1)])]
        let rects = LoomKeyframeGeometryMath.maskRects(k)
        XCTAssertEqual(rects?.count, 2)
        XCTAssertEqual(rects?[0], CGRect(x: 5, y: 20, width: 5, height: 30))
        XCTAssertEqual(rects?[1], .zero)

        k.lists["maskRect"] = [.list([.double(0), .double(0), .double(10), .double(10)])]
        XCTAssertNil(LoomKeyframeGeometryMath.maskRects(k))
    }

    func testConjugatedMatrixScalesAndConjugatesAroundPivot() {
        let identity = LoomKeyframeGeometryMath.conjugated(.identity, pivot: CGPoint(x: 10, y: 20), scaleX: 2, scaleY: 4)
        XCTAssertEqual(identity.m11, 1, accuracy: 1e-9)
        XCTAssertEqual(identity.m22, 1, accuracy: 1e-9)
        XCTAssertEqual(identity.m41, 0, accuracy: 1e-9)
        XCTAssertEqual(identity.m42, 0, accuracy: 1e-9)
        XCTAssertEqual(identity.m44, 1, accuracy: 1e-9)

        let translate = LoomPlanarMatrix(m11: 1, m12: 0, m14: 0, m21: 0, m22: 1, m24: 0, m41: 5, m42: 3, m44: 1)
        let scaled = LoomKeyframeGeometryMath.conjugated(translate, pivot: CGPoint(x: 10, y: 20), scaleX: 2, scaleY: 4)
        XCTAssertEqual(scaled.m41, 10, accuracy: 1e-9)
        XCTAssertEqual(scaled.m42, 12, accuracy: 1e-9)

        let scale2 = LoomPlanarMatrix(m11: 2, m12: 0, m14: 0, m21: 0, m22: 2, m24: 0, m41: 0, m42: 0, m44: 1)
        let aroundPivot = LoomKeyframeGeometryMath.conjugated(scale2, pivot: CGPoint(x: 10, y: 20), scaleX: 0, scaleY: 0)
        XCTAssertEqual(aroundPivot.m11, 2, accuracy: 1e-9)
        XCTAssertEqual(aroundPivot.m22, 2, accuracy: 1e-9)
        XCTAssertEqual(aroundPivot.m41, -10, accuracy: 1e-9)
        XCTAssertEqual(aroundPivot.m42, -20, accuracy: 1e-9)
    }

    func testConjugatedMatrixHandlesShearPerspectiveAndNegativeScale() {
        let matrix = LoomPlanarMatrix(
            m11: 1.5, m12: 0.25, m14: 0.002,
            m21: -0.5, m22: 2.0, m24: -0.004,
            m41: 8.0, m42: -12.0, m44: 1.25
        )
        let result = LoomKeyframeGeometryMath.conjugated(matrix, pivot: CGPoint(x: 10, y: -5), scaleX: -2, scaleY: 4)
        XCTAssertEqual(result.m11, 1.49, accuracy: 1e-9)
        XCTAssertEqual(result.m12, -0.495, accuracy: 1e-9)
        XCTAssertEqual(result.m14, -0.001, accuracy: 1e-9)
        XCTAssertEqual(result.m21, 0.24, accuracy: 1e-9)
        XCTAssertEqual(result.m22, 2.005, accuracy: 1e-9)
        XCTAssertEqual(result.m24, -0.001, accuracy: 1e-9)
        XCTAssertEqual(result.m41, -17.2, accuracy: 1e-9)
        XCTAssertEqual(result.m42, -39.275, accuracy: 1e-9)
        XCTAssertEqual(result.m44, 1.255, accuracy: 1e-9)
    }
}
