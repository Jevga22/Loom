import Foundation
import LoomGeometry
@testable import LoomUI
import XCTest

final class HostedViewPoseTests: XCTestCase {
    private let turned = LoomTransform3D.identity.translatedBy(x: 5, y: 7, z: 9).rotatedBy(angle: .pi / 6, x: 1, y: 0, z: 0)

    func testAnIdentityStaysAnIdentity() {
        XCTAssertEqual(LoomTransform3D.identity.hostedViewPose(anchor: CGPoint(x: 40, y: 30), isFlipped: true), .identity)
        XCTAssertEqual(LoomTransform3D.identity.hostedViewPose(anchor: CGPoint(x: 40, y: 30), isFlipped: false), .identity)
    }

    func testAScaleKeepsItsPlaceRelativeToTheAnchor() {
        let pose = LoomTransform3D.identity.scaledBy(x: 2, y: 3, z: 1).hostedViewPose(anchor: CGPoint(x: 10, y: 20), isFlipped: true)
        XCTAssertEqual(pose, LoomTransform3D.identity.translatedBy(x: 10, y: 40, z: 0).scaledBy(x: 2, y: 3, z: 1))
    }

    func testDepthIsFlattened() {
        let pose = turned.hostedViewPose(anchor: .zero, isFlipped: true)
        XCTAssertEqual([pose.m13, pose.m23, pose.m33, pose.m43], [0, 0, 1, 0])
        XCTAssertEqual(pose.m22, turned.m22, accuracy: 1e-9)
    }

    func testAnUnflippedHostMirrorsTheVerticalAxis() {
        let pose = LoomTransform3D.identity.translatedBy(x: 4, y: 6, z: 0).hostedViewPose(anchor: CGPoint(x: 1, y: 2), isFlipped: false)
        XCTAssertEqual(pose.m41, 4)
        XCTAssertEqual(pose.m42, -6)
        XCTAssertEqual(pose.m22, 1)
    }
}
