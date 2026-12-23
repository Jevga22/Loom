import XCTest
@testable import LoomCoreAnimation

final class KeyframeMaskPolicyTests: XCTestCase {
    func testSharedKeysAndVertices() {
        XCTAssertEqual(LoomKeyframeMaskPolicy.matrixKey, "loom.kf.matrix")
        XCTAssertEqual(LoomKeyframeMaskPolicy.maskKey, "loom.kf.maskRect")
        XCTAssertEqual(LoomKeyframeMaskPolicy.maskName, "loom.kf.mask")
        XCTAssertEqual(LoomKeyframeMaskPolicy.marker, LoomKeyframeMaskPolicy.matrixKey)
        XCTAssertEqual(LoomKeyframeMaskPolicy.serialKey, "loom.kf.serial")
        XCTAssertEqual(LoomKeyframeMaskPolicy.startKey, "loom.kf.start")
        XCTAssertEqual(LoomKeyframeMaskPolicy.vertices, 12)
    }

    func testMaskGeometryAndPoseSelection() {
        let bounds = CGRect(x: 10, y: 20, width: 100, height: 40)
        XCTAssertEqual(LoomKeyframeMaskPolicy.anchorPoint(in: bounds, normalized: CGPoint(x: 0.25, y: 0.5)), CGPoint(x: 35, y: 40))
        XCTAssertTrue(LoomKeyframeMaskPolicy.usesPoseMatrices(poseCount: 2, rectCount: 2))
        XCTAssertFalse(LoomKeyframeMaskPolicy.usesPoseMatrices(poseCount: 2, rectCount: 3))
    }

    func testTranslationOffsetDistinguishesZeroAndNonzero() {
        XCTAssertNil(LoomKeyframeMaskPolicy.translationOffset(xs: [0], ys: [0], index: 0))
        XCTAssertEqual(LoomKeyframeMaskPolicy.translationOffset(xs: [3], ys: nil, index: 0), CGPoint(x: 3, y: 0))
        XCTAssertEqual(LoomKeyframeMaskPolicy.translationOffset(xs: nil, ys: [-2], index: 0), CGPoint(x: 0, y: -2))
    }

    func testConjugationReuseAndFlipParameters() {
        XCTAssertEqual(LoomKeyframeMaskPolicy.zRowConjugation(m31: 2, m32: 3, m34: 4, scale: CGSize(width: 0, height: 2), pivot: CGPoint(x: 5, y: 6)).m31, 22)
        XCTAssertEqual(LoomKeyframeMaskPolicy.zRowConjugation(m31: 2, m32: 3, m34: 4, scale: CGSize(width: 2, height: 0), pivot: CGPoint(x: 5, y: 6)).m32, 27)
        XCTAssertTrue(LoomKeyframeMaskPolicy.canReuseDetachedMask(sourceSerial: 7, detachedSerial: 7, detachedSize: CGSize(width: 10, height: 20), targetSize: CGSize(width: 10, height: 20)))
        XCTAssertFalse(LoomKeyframeMaskPolicy.canReuseDetachedMask(sourceSerial: 7, detachedSerial: 8, detachedSize: CGSize(width: 10, height: 20), targetSize: CGSize(width: 10, height: 20)))
        XCTAssertFalse(LoomKeyframeMaskPolicy.canReuseDetachedMask(sourceSerial: 7, detachedSerial: nil, detachedSize: CGSize(width: 10, height: 20), targetSize: CGSize(width: 10, height: 20)))
        XCTAssertEqual(LoomKeyframeMaskPolicy.flipTransformParameters(flips: false, height: 40).d, 1)
        XCTAssertEqual(LoomKeyframeMaskPolicy.flipTransformParameters(flips: true, height: 40).d, -1)
        XCTAssertEqual(LoomKeyframeMaskPolicy.flipTransformParameters(flips: true, height: 40).ty, 40)
    }

    func testAnimationBeginTimePlanBranches() {
        XCTAssertEqual(LoomKeyframeMaskPolicy.animationBeginTimePlan(beginTime: 3, storedStart: 5), MaskAnimationBeginTimePlan(beginTime: 3, fillModeBackwards: false))
        XCTAssertEqual(LoomKeyframeMaskPolicy.animationBeginTimePlan(beginTime: 0, storedStart: 5), MaskAnimationBeginTimePlan(beginTime: 5, fillModeBackwards: true))
        XCTAssertEqual(LoomKeyframeMaskPolicy.animationBeginTimePlan(beginTime: 0, storedStart: nil), MaskAnimationBeginTimePlan(beginTime: nil, fillModeBackwards: false))
    }
}
