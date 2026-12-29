import LoomCompiler
@testable import LoomCore
import LoomGeometry
@testable import LoomUI
import XCTest

final class HitWalkTests: XCTestCase {
    private final class Host: LoomHitWalkHost {
        static var poses: [String: LoomTransform3D] = [:]
        static var window: Range<Int>?
        static func localPose(_ e: Element) -> LoomTransform3D? { poses[e.style.id] }
        static func inHitShape(_ e: Element, _ p: CGPoint) -> Bool { !e.style.roundHit || inHitCircle(e.frame.size, p) }
        static func lazyHitWindow(_ e: Element, _ p: CGPoint) -> Range<Int>? { window }

        let session: LoomLayoutSession
        private let width: CGFloat

        init(_ source: String, width: CGFloat = 200) throws {
            self.width = width
            session = LoomLayoutSession(document: try LoomCompiler.compile(source), measurer: FixedTextMeasurer(), trust: .app, visibleRowsOnly: true)
            layout()
        }

        func layout() {
            _ = session.runtime.flush()
            session.engine.placePage(session.runtime, in: CGSize(width: width, height: 200), realizedRowsOnly: true)
        }

        func element(_ id: String) throws -> Element { try XCTUnwrap(session.runtime.root.style.id == id ? session.runtime.root : session.runtime.root.descendant(id: id), id) }

        func hit(_ x: CGFloat, _ y: CGFloat, posing: Bool = false, _ match: (Element) -> Bool = { !$0.style.id.isEmpty }) -> String? {
            let p = CGPoint(x: x, y: y)
            let transforms = Self.poses
            if !posing { Self.poses = [:] }
            defer { Self.poses = transforms }
            let found = walkPosingHit(session.runtime.root, p, posing) { e, _ in match(e) }
            return found.map { "\($0.0.style.id) \(Int($0.1.x)),\(Int($0.1.y))" }
        }

        func all(_ x: CGFloat, _ y: CGFloat, posing: Bool = false) -> [String] {
            var ids: [String] = []
            XCTAssertNil(hit(x, y, posing: posing) { ids.append($0.style.id); return false })
            return ids
        }
    }

    override func tearDown() {
        Host.poses = [:]
        Host.window = nil
        super.tearDown()
    }

    func testOnlyRowsNearThePointAndThePinnedOneAreTried() throws {
        for posing in [false, true] {
            let host = try Host("ScrollView { List(spacing: 0) { for i in range(0, 12) key i { Rect().frame(width: 200, height: 20).id(\"r\\(i)\") } } }.id(\"list\")")
            let rows = try XCTUnwrap(host.session.runtime.lazyForEaches.first)
            for index in 0..<12 where index != 5 { host.session.runtime.realize(rows, row: index) }
            host.layout()
            XCTAssertEqual(host.hit(10, 65, posing: posing), "r3 10,5")
            Host.window = 4..<8
            XCTAssertEqual(host.hit(10, 65, posing: posing), "list 10,65")
            XCTAssertEqual(host.hit(10, 125, posing: posing), "r6 10,5")
            XCTAssertEqual(host.hit(10, 105, posing: posing), "list 10,105")
            let behind = try host.element("r4"), place = behind.frame
            behind.frame = try host.element("r6").frame
            XCTAssertEqual(host.all(10, 125, posing: posing), ["r6", "r4", "", "list"])
            behind.frame = place

            let pinned = try XCTUnwrap(rows.lazyRows?[1])
            rows.pinnedRow = (pinned, 100)
            XCTAssertEqual(host.hit(10, 125, posing: posing), "r1 10,5")
            XCTAssertEqual(host.all(10, 125, posing: posing).prefix(2), ["r1", "r6"])
            Host.window = 0..<4
            XCTAssertEqual(host.all(10, 25, posing: posing), ["", "list"])
            Host.window = nil
            XCTAssertEqual(host.hit(10, 125, posing: posing), "r1 10,5")
            XCTAssertEqual(host.hit(10, 25, posing: posing), "list 10,25")
            rows.pinnedRow = nil
            XCTAssertEqual(host.hit(10, 25, posing: posing), "r1 10,5")
        }
    }

    func testOnlyTheHeaderOfAPinnedRowIsHitWhereItIsPinned() throws {
        for posing in [false, true] {
            let host = try Host("""
            ScrollView { List(spacing: 0) { for i in range(0, 6) key i {
                if i == 0 { Rect().frame(width: 200, height: 20).sticky().id("head") }
                Rect().frame(width: 200, height: 20).id("r\\(i)")
            } } }.id("list")
            """)
            let rows = try XCTUnwrap(host.session.runtime.lazyForEaches.first)
            for index in 0..<6 { host.session.runtime.realize(rows, row: index) }
            host.layout()
            rows.pinnedRow = (try XCTUnwrap(rows.lazyRows?[0]), 60)
            XCTAssertEqual(host.all(10, 65, posing: posing).filter { !$0.isEmpty }, ["head", "r2", "list"])
            XCTAssertEqual(host.hit(10, 25, posing: posing), "r0 10,5")
            XCTAssertEqual(host.hit(10, 85, posing: posing), "r3 10,5")
            XCTAssertEqual(host.hit(10, 5, posing: posing), "list 10,5")
            XCTAssertEqual(rows.pinnedViews.map(\.style.id), ["head"])
        }
    }

    func testOnlyAttachedPagesAndTheChosenAlternativeAreHit() throws {
        let pages = try Host("""
        state page = 0
        Pager(selection: $page) { for i in range(4) key i { Rect().id("page-\\(i)") } }.frame(width: 100, height: 40)
        """)
        let fits = try Host("ViewThatFits { Rect().frame(width: 900, height: 40).id(\"wide\"); Rect().frame(width: 50, height: 40).id(\"narrow\") }")
        let pager = try XCTUnwrap(pages.element("page-2").layoutParent), wide = try fits.element("wide"), narrow = try fits.element("narrow")
        wide.frame = narrow.frame
        let p = CGPoint(x: narrow.frame.midX, y: narrow.frame.midY)
        for posing in [false, true] {
            pager.scrollOffset.x = 0
            XCTAssertEqual(pages.hit(10, 5, posing: posing), "page-0 10,5")
            pager.scrollOffset.x = 200
            XCTAssertNil(pages.hit(10, 5, posing: posing))
            XCTAssertNotNil(fits.hit(p.x, p.y, posing: posing) { $0 === narrow })
            XCTAssertNil(fits.hit(p.x, p.y, posing: posing) { $0 === wide })
        }
    }
}
