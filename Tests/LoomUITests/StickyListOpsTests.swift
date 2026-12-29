import AppKit
import XCTest
import LoomCompiler
import LoomCore
import LoomUI

final class StickyListOpsTests: XCTestCase {
    private func makeList(_ doc: Document, rows: [Value]) throws -> (LoomView, LoomRustSession, Element) {
        let view = LoomView(document: doc, initialState: ["rows": .list(rows)], frame: NSRect(x: 0, y: 0, width: 360, height: 240), trust: .app)
        view.updateNow(); XCTAssertTrue(adoptPlacedRows(view))
        return (view, view.runtime, try XCTUnwrap(view.runtime.lazyForEaches.first))
    }

    func testStickyBatchTracksIndicesFixedHeadersAndDependencies() throws {
        let doc = try LoomCompiler.compile("""
        state rows = []
        state settings = ["enabled": true, "label": ""]
        state showAlternate = false
        ScrollView {
            List {
                for row in rows key row.id {
                    if settings.enabled && row.header {
                        Text(row.title + settings.label).frame(height: 40).sticky(row.fixed ? "fixed" : true)
                    } else if showAlternate && row.alternate {
                        Text(row.title).frame(height: 40).section()
                    } else {
                        Text(row.title + settings.label).frame(height: 40).fillWidth()
                    }
                }
            }
        }.fillHeight()
        """)
        func row(_ id: Int, header: Bool = false, fixed: Bool = false, alternate: Bool = false) -> Value {
            .record(["id": .int(id), "title": .string(String(id)), "header": .bool(header),
                     "fixed": .bool(fixed), "alternate": .bool(alternate)])
        }
        let initial = (0..<10_000).map { row($0, header: $0 == 4 || $0 == 9_000, fixed: $0 == 4, alternate: $0 == 9_500) }
        let (view, runtime, list) = try makeList(doc, rows: initial)
        XCTAssertEqual(try runtime.headers(list).sticky, [4, 9_000])
        XCTAssertTrue(try runtime.headers(list).fixed)

        let before = runtime.stats.evaluations
        XCTAssertTrue(runtime.applyListOps("rows", [
            .remove(key: .int(4), at: 4),
            .insert(at: 2, record: row(10_000, header: true)),
            .move(key: .int(9_000), to: 50, from: 9_000),
            .patch(key: .int(9_500), fields: ["title": .string("changed")], at: 9_500),
        ]))
        runtime.set("settings", .record(["enabled": .bool(true), "label": .string("!")]))
        view.updateNow(); XCTAssertTrue(adoptPlacedRows(view))
        XCTAssertEqual(try runtime.headers(list).sticky, [2, 50])
        XCTAssertEqual(list.sectionRows, [2, 50])
        XCTAssertFalse(try runtime.headers(list).fixed)
        XCTAssertLessThan(runtime.stats.evaluations - before, 1_000)

        runtime.set("showAlternate", .bool(true))
        view.updateNow(); XCTAssertTrue(adoptPlacedRows(view))
        XCTAssertEqual(list.sectionRows, [2, 50, 9_500])
        runtime.set("settings", .record(["enabled": .bool(false), "label": .string("!")]))
        view.updateNow(); XCTAssertTrue(adoptPlacedRows(view))
        XCTAssertNil(try runtime.headers(list).sticky)
        XCTAssertEqual(list.sectionRows, [9_500])
        runtime.set("settings", .record(["enabled": .bool(true), "label": .string("!")]))
        view.updateNow(); XCTAssertTrue(adoptPlacedRows(view))
        XCTAssertEqual(try runtime.headers(list).sticky, [2, 50])
    }
}
