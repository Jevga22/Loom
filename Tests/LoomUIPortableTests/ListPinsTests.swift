import LoomCompiler
@testable import LoomCore
@testable import LoomUI
import XCTest

final class ListPinsTests: XCTestCase {
    private final class Page {
        let session: LoomLayoutSession
        private let size: CGSize

        init(_ source: String, height: CGFloat = 100, rightToLeft: Bool = false) throws {
            session = LoomLayoutSession(document: try LoomCompiler.compile(source), measurer: FixedTextMeasurer(), trust: .app, visibleRowsOnly: true)
            size = CGSize(width: 200, height: height)
            session.engine.rightToLeft = rightToLeft
            layout()
        }

        func layout() {
            _ = session.runtime.flush()
            for list in session.runtime.lazyForEaches { for index in 0..<list.rowCount { session.runtime.realize(list, row: index) } }
            _ = session.runtime.flush()
            session.engine.placePage(session.runtime, in: size, realizedRowsOnly: true)
        }

        func list(_ index: Int = 0) throws -> Element {
            let lists = session.runtime.lazyForEaches
            return try XCTUnwrap(lists.indices.contains(index) ? lists[index] : nil)
        }
    }

    private func column(_ extra: String = "") -> String {
        """
        state rows = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]
        ScrollView { VStack(alignment: .leading, spacing: 0) {
            Rect().frame(width: 200, height: 30)
            List(spacing: 0) { for row in rows key row { Rect().frame(width: 200, height: 10 + row * 2) } }.padding(top: 5)
        } }\(extra)
        """
    }

    func testAListKnowsItsScrollAndWhereItStarts() throws {
        let page = try Page(column())
        let place = try XCTUnwrap(try page.list().verticalListPlace)
        XCTAssertTrue(place.scroll === page.session.runtime.root)
        XCTAssertEqual(place.top, 35)
        let rows = "for i in range(0, 3) key i { Rect() }"
        for source in ["ScrollView { HList { \(rows) } }", "ScrollView { ScrollView(.horizontal) { VStack { List { \(rows) } } } }", "List { \(rows) }"] {
            let page = try Page(source)
            XCTAssertNil(try page.list().verticalListPlace, source)
        }
    }

    private func strip(rightToLeft: Bool) throws -> Page {
        try Page("""
        state items = [1, 2, 3, 4, 5, 6, 7, 8, 9]
        ScrollView(.horizontal) { HStack(spacing: 0) {
            Rect().frame(width: 15, height: 20)
            HList(spacing: 0) { for item in items key item { Rect().frame(width: 40 + item * 2, height: 20) } }.padding(leading: 10, trailing: 25)
        } }
        """, height: 40, rightToLeft: rightToLeft)
    }

    func testOnlyStripsInAHorizontalScrollAreAnchored() throws {
        let vertical = try Page(column())
        XCTAssertEqual(try vertical.list().listPlace?.scroll.kind, .scroll)
        for source in ["HList { for i in range(0, 3) key i { Rect() } }", "ScrollView(.horizontal) { VStack { List { for i in range(0, 3) key i { Rect() } } } }"] {
            let page = try Page(source)
            XCTAssertNil(try page.list().listPlace, source)
        }
        let page = try strip(rightToLeft: false), list = try page.list()
        XCTAssertEqual(list.listPlace?.scroll.kind, .hscroll)
        XCTAssertNil(list.verticalListPlace)
    }
}
