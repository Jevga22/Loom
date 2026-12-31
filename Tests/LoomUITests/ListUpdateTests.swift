import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class ListUpdateTests: XCTestCase {
    private static let source = """
    state query = ""
    state items = []
    ScrollView {
        List(spacing: 0) {
            for item in filter(items, i => query == "" || contains(i.title, query)) key item.id {
                VStack(spacing: 2) {
                    Text(query == "" ? item.title : "\\(query): \\(item.title)")
                    Text(item.text)
                }.frame(height: item.height).fillWidth().background("card").id("row\\(item.id)")
            }
        }
    }
    """

    private func record(_ id: Int, _ text: String = "Later tonight") -> Value {
        .record(["id": .int(id), "title": .string(id % 3 == 0 ? "Station \(id)" : "Chat station \(id)"), "text": .string(text), "height": .int(40 + id % 4 * 10)])
    }

    private func make(_ count: Int = 300) throws -> (view: LoomView, window: NSWindow, scroll: Element, list: Element) {
        let view = try loomView(Self.source, width: 320, height: 600)
        let window = makeWindow(view, style: [.titled])
        view.runtime.set("items", .list((0..<count).map { record($0) }))
        view.updateNow()
        return (view, window, try XCTUnwrap(view.firstScroll()), try XCTUnwrap(view.runtime.lazyForEaches.first))
    }

    private func isAhead(_ index: Int, _ list: Element, _ scroll: Element) -> Bool {
        let y = list.rowOffsets[index] - scroll.scrollOffset.y
        return y + list.rowHeightList[index] < -scroll.frame.height * 0.3 || y > scroll.frame.height * 1.3
    }

    private func checkRows(_ list: Element, _ scroll: Element, _ context: String = "", file: StaticString = #filePath, line: UInt = #line) {
        let realized = rows(list)
        for (index, row) in realized {
            XCTAssertEqual(row.layoutChildren.first?.frame.minY, list.rowOffsets[index], "row \(index) \(context)", file: file, line: line)
        }
        for index in 0..<list.rowCount {
            let y = list.rowOffsets[index] - scroll.scrollOffset.y
            guard y < scroll.frame.height, y + list.rowHeightList[index] > 0 else { continue }
            let layer = realized[index]?.layoutChildren.first?.renderObject as? CALayer
            XCTAssertNotNil(layer?.superlayer, "row \(index) is on screen without a layer \(context)", file: file, line: line)
        }
    }

    func testMovingOneRowKeepsTheRowsPreparedAhead() throws {
        let (view, window, scroll, list) = try make()
        defer { window.close() }
        view.scroll(scroll, by: 4000)
        let before = rows(list)
        let ahead = before.filter { isAhead($0.key, list, scroll) }.values.map(ObjectIdentifier.init)
        XCTAssertGreaterThan(ahead.count, 20)
        let layers = view.metrics.createdLayers
        XCTAssertTrue(view.runtime.applyListOps("items", [.move(key: .int(200), to: 0, from: 200)]))
        view.updateNow()
        XCTAssertTrue(Set(rows(list).values.map(ObjectIdentifier.init)).isSuperset(of: ahead))
        XCTAssertLessThan(view.metrics.createdLayers - layers, 12)
        checkRows(list, scroll)
    }

    func testRowsArePreparedAheadAfterAFilterChanges() throws {
        let (view, window, scroll, list) = try make()
        defer { window.close() }
        for query in ["tation", "Station", ""] {
            view.runtime.set("query", .string(query))
            view.updateNow()
            checkRows(list, scroll, query)
            view.scroll(scroll, by: scroll.frame.height * 2)
            XCTAssertGreaterThan(rows(list).keys.filter { isAhead($0, list, scroll) }.count, 10, query)
            checkRows(list, scroll, query)
        }
    }

    func testRowsStayAtTheirOffsetsAfterRandomUpdates() throws {
        for seed in 0..<12 {
            var random = FuzzRNG(seed: UInt64(seed))
            let (view, window, scroll, list) = try make(160)
            defer { window.close() }
            var next = 1000
            for step in 0..<40 {
                switch random.int(0..<7) {
                case 0, 1: view.runtime.set("query", .string(["", "s", "tation", "Chat", "Station", "nothing"][random.int(0..<6)]))
                case 2:
                    next += 1
                    XCTAssertTrue(view.runtime.applyListOps("items", [.insert(at: random.int(0..<100), record: record(next))]))
                case 3: view.runtime.set("items", .list((0..<random.int(1..<200)).map { record($0, "Round \(step)") }))
                case 4: view.scroll(scroll, by: CGFloat(random.int(-900..<1400)))
                case 5: RunLoop.main.run(mode: .default, before: Date())
                default:
                    view.scroll(scroll, by: CGFloat(random.int(-300..<300)))
                    view.runtime.set("query", .string(["", "s", "hat"][random.int(0..<3)]))
                }
                view.updateNow()
                checkRows(list, scroll, "seed \(seed) step \(step)")
            }
        }
    }
}
