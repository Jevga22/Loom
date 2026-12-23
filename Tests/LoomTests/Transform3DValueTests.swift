import LoomCore
import LoomGeometry
import XCTest

final class Transform3DValueTests: XCTestCase {
    func testAffineAndMatrix() {
        let affine = Value.list([.double(1.5), .int(2), .int(3), .int(4), .int(-5), .int(6)])
        let matrix = Value.list((1...16).map(Value.int))
        let a = LoomTransform3D(m11: 1.5, m12: 2, m13: 0, m14: 0, m21: 3, m22: 4, m23: 0, m24: 0,
                                m31: 0, m32: 0, m33: 1, m34: 0, m41: -5, m42: 6, m43: 0, m44: 1)
        let m = LoomTransform3D(m11: 1, m12: 2, m13: 3, m14: 4, m21: 5, m22: 6, m23: 7, m24: 8,
                                m31: 9, m32: 10, m33: 11, m34: 12, m41: 13, m42: 14, m43: 15, m44: 16)
        XCTAssertEqual(LoomTransform3D(loom: affine), a)
        XCTAssertEqual(LoomTransform3D(loom: matrix), m)
        XCTAssertEqual(LoomTransform3D(loom: .record(["matrix": matrix])), m)
        XCTAssertEqual(LoomTransform3D(loom: .record(["value": affine])), a)
        XCTAssertEqual(LoomTransform3D(loom: .record(["matrix": matrix, "value": affine])), m)
        XCTAssertNil(LoomTransform3D(loom: .record(["matrix": .null, "value": affine])))
    }

    func testInvalidInput() {
        XCTAssertEqual(LoomTransform3D(loom: .list([.string("bad"), .int(2), .int(3), .int(4), .int(5), .int(6)]))?.m11, 0)
        XCTAssertNil(LoomTransform3D(loom: .null))
        XCTAssertNil(LoomTransform3D(loom: .list([])))
        XCTAssertNil(LoomTransform3D(loom: .list(Array(repeating: .int(1), count: 15))))
    }
}
