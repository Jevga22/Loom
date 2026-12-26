import Foundation
import LoomCompiler
import LoomCore
@testable import LoomUI
import XCTest

final class MovedRowPlaceTests: XCTestCase {
    private typealias Page = (view: LoomView, scroll: Element)

    private func open(_ source: String, _ name: String, _ value: Value, at offset: CGFloat) throws -> Page {
        let view = LoomView(document: try LoomCompiler.compile(source), context: LoomUIContext(theme: .light, localize: { $0 }), frame: CGRect(x: 0, y: 0, width: 100, height: 700), trust: .app)
        view.runtime.set(name, value)
        view.updateNow()
        let scroll = try XCTUnwrap(view.firstScroll())
        for _ in 0..<2 {
            view.scroll(scroll, toOffset: offset, animated: false)
            view.updateNow()
        }
        XCTAssertEqual(scroll.scrollOffset.y, offset)
        return (view, scroll)
    }

    private func chats(at offset: CGFloat, tall: Int? = nil) throws -> Page {
        func rows(_ ids: Range<Int>) -> Value { .list(ids.map { .record(["id": .int($0), "height": .int($0 == tall ? 900 : 70)]) }) }
        return try open("""
        state rows = ["pinned": [], "rest": []]
        ScrollView { List(spacing: 0) {
            for row in rows.pinned key row.id { Rect().frame(width: 100, height: row.height).id(str(row.id)) }
            for row in rows.rest key row.id { Rect().frame(width: 100, height: row.height).id(str(row.id)) }
        } }.frame(width: 100, height: 700)
        """, "rows", .record(["pinned": rows(0..<5), "rest": rows(5..<60)]), at: offset)
    }

    private func move(_ rows: [(id: Int, to: Int)], in field: String, of page: Page) {
        XCTAssertTrue(page.view.runtime.applyListOps("rows", field: field, rows.map { .move(key: .int($0.id), to: $0.to) }))
        page.view.updateNow()
    }

    private func shown(_ page: Page) -> [Int: CGFloat] {
        var tops: [Int: CGFloat] = [:]
        page.scroll.forEachDescendant { row in
            guard let id = Int(row.style.id) else { return }
            let frame = LoomFocusTraversal.absoluteFrame(row)
            if frame.maxY > 0, frame.minY < 700 { tops[id] = frame.minY }
        }
        return tops
    }

    private func check(_ page: Page, _ ids: [Int], _ tops: [CGFloat], _ name: String) {
        let shown = shown(page).sorted { $0.value < $1.value }
        XCTAssertEqual(shown.map(\.key), ids, name)
        XCTAssertEqual(shown.map(\.value), tops, name)
    }

    func testTheListKeepsItsPlaceWhenAListOperationMovesRows() throws {
        let cases: [(name: String, start: CGFloat, field: String, moves: [(id: Int, to: Int)], end: CGFloat, ids: [Int])] = [
            ("the first visible row to the top", 725, "rest", [(10, 0)], 725, [9] + Array(11...20)),
            ("the first visible row to the end", 725, "rest", [(10, 54)], 655, [9] + Array(11...20)),
            ("a row from below to the top", 725, "rest", [(40, 0)], 795, Array(10...20)),
            ("the third visible row to the top", 725, "rest", [(12, 0)], 795, [10, 11] + Array(13...21)),
            ("several rows to the top", 725, "rest", [(10, 0), (12, 0), (40, 0)], 865, [9, 11] + Array(13...21)),
            ("the first visible row of an earlier list to its top", 165, "pinned", [(2, 0)], 165, [1] + Array(3...12)),
        ]
        let tops = (0..<11).map { CGFloat($0) * 70 - 25 }
        for (name, start, field, moves, end, ids) in cases {
            let page = try chats(at: start), first = Int(start) / 70
            check(page, Array(first...first + 10), tops, name)
            move(moves, in: field, of: page)
            XCTAssertEqual(page.scroll.scrollOffset.y, end, name)
            check(page, ids, tops, name)
        }
    }

    func testAListWithoutAnotherVisibleRowDoesNotFollowTheMovedOne() throws {
        for (target, ids, tops) in [(0, [10, 5, 6, 7, 8], [-450, 450, 520, 590, 660]), (54, Array(12...22), (0...10).map { CGFloat($0) * 70 - 30 })] as [(Int, [Int], [CGFloat])] {
            let page = try chats(at: 800, tall: 10)
            check(page, [10], [-100], "\(target)")
            move([(10, target)], in: "rest", of: page)
            XCTAssertEqual(page.scroll.scrollOffset.y, 800, "\(target)")
            check(page, ids, tops, "\(target)")
        }
    }

    private func photos(_ ids: [Int]) -> Value { .list(ids.map { .record(["id": .int($0)]) }) }

    private func grid(under header: Int, at offset: CGFloat) throws -> Page {
        try open("""
        state photos = []
        ScrollView { VStack(spacing: 0) {
            Rect().frame(width: 100, height: \(header))
            LazyGrid(columns: 3, spacing: 0, rowSpacing: 0) { for photo in photos key photo.id { Rect().frame(width: 10, height: 50).id(str(photo.id)) } }
        } }.frame(width: 100, height: 700)
        """, "photos", photos(Array(0..<90)), at: offset)
    }

    func testAGridKeepsItsPlaceWhenItsFirstVisibleCellsLeave() throws {
        let cases: [(name: String, header: Int, start: CGFloat, cells: [Int], end: CGFloat)] = [
            ("the first visible cell leaves", 0, 60, [3], 60),
            ("the first two leave", 0, 60, [3, 4], 60),
            ("the first row leaves", 0, 60, [3, 4, 5], 10),
            ("the second visible cell leaves", 0, 60, [4], 60),
            ("the first cell leaves below the header", 100, 60, [0], 60),
            ("the first visible cell leaves past the header", 100, 170, [3], 170),
        ]
        for (name, header, start, cells, end) in cases {
            let page = try grid(under: header, at: start)
            let ids = (0..<90).filter { !cells.contains($0) }
            page.view.runtime.set("photos", photos(ids))
            page.view.updateNow()
            XCTAssertEqual(page.scroll.scrollOffset.y, end, name)
            var expected: [Int: CGFloat] = [:]
            for (index, id) in ids.enumerated() {
                let top = CGFloat(header + index / 3 * 50) - end
                if top > -50, top < 700 { expected[id] = top }
            }
            XCTAssertEqual(shown(page), expected, name)
        }
    }

    func testAGridKeepsItsPlaceWhenItsFirstRowOfCellsMoves() throws {
        let page = try grid(under: 100, at: 60)
        let before = shown(page)
        XCTAssertEqual(before.count, 42)
        XCTAssertTrue(page.view.runtime.applyListOps("photos", (0..<3).map { .move(key: .int($0), to: 89) }))
        page.view.updateNow()
        XCTAssertEqual(page.scroll.scrollOffset.y, 10)
        XCTAssertEqual(shown(page), before.filter { $0.key > 2 })
    }
}
