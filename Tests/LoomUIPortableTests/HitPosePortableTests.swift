import LoomCompiler
import LoomCore
import LoomGeometry
@testable import LoomUI
import XCTest

final class HitPosePortableTests: XCTestCase {
    private final class Host: LoomHitPoseHost {
        static var poses: [String: LoomTransform3D] = [:]
        static func localPose(_ e: Element) -> LoomTransform3D? { poses[e.style.id] }

        let session: LoomLayoutSession

        init() throws {
            session = LoomLayoutSession(document: try LoomCompiler.compile("""
            ZStack(alignment: .topLeading) {
                ZStack(alignment: .topLeading) {
                    Rect().frame(width: 20, height: 10).id("leaf")
                }.frame(width: 100, height: 100).padding(leading: 40).id("box")
            }.frame(width: 200, height: 200).id("root")
            """), measurer: ZeroTextMeasurer())
            _ = session.layout(in: CGSize(width: 200, height: 200))
        }

        func element(_ id: String) throws -> Element {
            var match = session.runtime.root.style.id == id ? session.runtime.root : nil
            session.runtime.root.forEachDescendant { if $0.style.id == id { match = $0 } }
            return try XCTUnwrap(match)
        }
    }

    override func tearDown() {
        Host.poses = [:]
        super.tearDown()
    }

    private func assertEqual(_ a: CGPoint?, _ b: CGPoint, line: UInt = #line) throws {
        let a = try XCTUnwrap(a, line: line)
        XCTAssertEqual(a.x, b.x, accuracy: 1e-9, line: line)
        XCTAssertEqual(a.y, b.y, accuracy: 1e-9, line: line)
    }

    func testUnposeUndoesTranslationScaleAndRotationAroundTheAnchor() throws {
        let leaf = try Host().element("leaf")
        let center = Host.poseCenter(leaf)
        XCTAssertEqual(Host.unpose(leaf, CGPoint(x: 3, y: 4)), CGPoint(x: 3, y: 4))

        Host.poses["leaf"] = LoomTransform3D.identity.translatedBy(x: 30, y: -5, z: 0)
        XCTAssertEqual(Host.unpose(leaf, CGPoint(x: 33, y: 4)), CGPoint(x: 3, y: 9))

        Host.poses["leaf"] = LoomTransform3D.identity.scaledBy(x: 2, y: 4, z: 1)
        try assertEqual(Host.unpose(leaf, CGPoint(x: center.x + 10, y: center.y + 8)), CGPoint(x: center.x + 5, y: center.y + 2))

        Host.poses["leaf"] = LoomTransform3D(rotationAngle: .pi / 2, x: 0, y: 0, z: 1)
        try assertEqual(Host.unpose(leaf, CGPoint(x: center.x, y: center.y + 6)), CGPoint(x: center.x + 6, y: center.y))

        Host.poses["leaf"] = LoomTransform3D.identity.scaledBy(x: 0, y: 1, z: 1)
        XCTAssertNil(Host.unpose(leaf, center))
    }

    func testPerspectiveRoundTripAndPointsBehindTheCamera() throws {
        var perspective = LoomTransform3D.identity
        perspective.m34 = -1 / 400
        let tilted = LoomTransform3D(rotationAngle: .pi / 4, x: 0, y: 1, z: 0).concatenating(perspective)
        let source = CGPoint(x: 30, y: 20), w = source.x * tilted.m14 + source.y * tilted.m24 + tilted.m44
        let drawn = CGPoint(x: (source.x * tilted.m11 + source.y * tilted.m21) / w, y: (source.x * tilted.m12 + source.y * tilted.m22) / w)
        try assertEqual(Host.unposed(drawn, tilted, about: .zero), source)
        try assertEqual(Host.untransform(drawn, tilted, .zero), source)

        var behind = LoomTransform3D.identity
        behind.m14 = -1
        XCTAssertNil(Host.unposed(CGPoint(x: -2, y: 0), behind, about: .zero))
    }

    func testNotedPosesMarkAncestorsOnlyWhenTheElementLeavesThem() throws {
        let host = try Host()
        let leaf = try host.element("leaf"), box = try host.element("box"), root = try host.element("root")
        Host.poses["leaf"] = LoomTransform3D.identity.translatedBy(x: 10, y: 0, z: 0)
        Host.notePose(leaf, true)
        XCTAssertNotEqual(leaf.hitFlags & Host.hitPosed, 0)
        XCTAssertNotEqual(root.hitFlags & Host.hitPosedBelow, 0)
        XCTAssertNotEqual(box.hitFlags & Host.hitMovedChild, 0)
        XCTAssertFalse(Host.escapesFrame(box))

        Host.poses["leaf"] = LoomTransform3D.identity.translatedBy(x: 100, y: 0, z: 0)
        Host.notePose(leaf, true)
        XCTAssertTrue(Host.escapesFrame(box))
        XCTAssertFalse(Host.escapesFrame(root))
        Host.notePose(leaf, false)
        XCTAssertEqual(leaf.hitFlags & Host.hitPosed, 0)
    }

    func testDrawnFrameAndPointFollowPosedAncestors() throws {
        let host = try Host()
        let leaf = try host.element("leaf"), box = try host.element("box")
        let resting = host.drawnFrameInRoot(leaf)
        XCTAssertEqual(resting, host.unposedFrameInRoot(leaf))
        Host.poses = ["leaf": LoomTransform3D.identity.translatedBy(x: 5, y: 7, z: 0), "box": LoomTransform3D.identity.translatedBy(x: 11, y: 13, z: 0)]
        Host.notePose(leaf, true)
        Host.notePose(box, true)
        XCTAssertEqual(host.drawnFrameInRoot(leaf), resting.offsetBy(dx: 16, dy: 20))
        XCTAssertEqual(host.unposedFrameInRoot(leaf), resting)
        let corner = CGPoint(x: resting.minX + 16, y: resting.minY + 20)
        XCTAssertEqual(host.drawnPoint(corner, in: leaf), .zero)
        XCTAssertTrue(host.drawnContains(leaf, corner))
        XCTAssertFalse(host.drawnContains(leaf, resting.origin))
    }

    func testRoundHitUsesTheShorterSide() {
        let size = CGSize(width: 40, height: 20)
        XCTAssertTrue(Host.inHitCircle(size, CGPoint(x: 20, y: 0)))
        XCTAssertFalse(Host.inHitCircle(size, CGPoint(x: 5, y: 10)))
    }
}
