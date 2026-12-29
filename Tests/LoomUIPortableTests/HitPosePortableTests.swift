import LoomCompiler
@testable import LoomCore
import LoomGeometry
@testable import LoomUI
import XCTest

final class HitPosePortableTests: XCTestCase {
    private final class Host: LoomHitWalkHost {
        static var poses: [String: LoomTransform3D] = [:]
        static func localPose(_ e: Element) -> LoomTransform3D? { poses[e.style.id] }
        static func inHitShape(_ e: Element, _ p: CGPoint) -> Bool { true }

        let session: LoomLayoutSession

        init(_ source: String, width: CGFloat) throws {
            session = LoomLayoutSession(document: try LoomCompiler.compile(source), measurer: ZeroTextMeasurer())
            _ = session.layout(in: CGSize(width: width, height: 200))
        }

        func element(_ id: String) throws -> Element { try XCTUnwrap(session.runtime.root.style.id == id ? session.runtime.root : session.runtime.root.descendant(id: id)) }

        func hit(_ x: CGFloat, _ y: CGFloat) -> String? {
            hit(session.runtime.root, CGPoint(x: x, y: y)) { !$0.style.id.isEmpty }.map { "\($0.0.style.id) \(Int($0.1.x)),\(Int($0.1.y))" }
        }
    }

    override func tearDown() {
        Host.poses = [:]
        super.tearDown()
    }

    func testNotedPosesMarkAncestorsOnlyWhenTheElementLeavesThem() throws {
        let host = try Host("""
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                Rect().frame(width: 20, height: 10).id("leaf")
            }.frame(width: 100, height: 100).padding(leading: 40).id("box")
        }.frame(width: 200, height: 200).id("root")
        """, width: 200)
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

    func testPosesAreReadOnlyWhereTheTreeSaysSo() throws {
        let host = try Host("""
        HStack(alignment: .top, spacing: 0) {
            ZStack(alignment: .topLeading) {
                ZStack(alignment: .bottomTrailing) { Rect().frame(width: 20, height: 20).id("inner") }.frame(width: 60, height: 60).id("box")
            }.frame(width: 100, height: 100).id("cell")
        }.id("root")
        """, width: 100)
        Host.poses["inner"] = LoomTransform3D.identity.translatedBy(x: -25, y: -5, z: 0)
        XCTAssertEqual(host.hit(43, 44), "inner 3,4")
        Host.notePose(try host.element("inner"), true)
        XCTAssertEqual(host.hit(43, 44), "box 43,44")
        try host.element("cell").hitFlags &= ~Host.hitMovedChild
        XCTAssertEqual(host.hit(43, 44), "box 43,44")
        try host.element("box").hitFlags &= ~Host.hitMovedChild
        XCTAssertEqual(host.hit(43, 44), "inner 3,4")
    }
}
