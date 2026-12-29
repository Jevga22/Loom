import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class RowLocalsTests: XCTestCase {
    func record(_ id: Int, _ name: String, _ on: Bool = true, _ tags: [String] = []) -> Value {
        .record(["id": .int(id), "name": .string(name), "on": .bool(on), "tags": .list(tags.map { .string($0) })])
    }

    private func heightHintList() throws -> LoomRustSession {
        try loomRuntime("""
        state items = []
        ScrollView {
            List(spacing: 3) {
                for item in items key item.id { Rect().frame(height: item.h) }
            }
        }
        """, trust: .app)
    }

    func testFractionalOffscreenHeightChangesRepositionRealizedRows() throws {
        let rt = try heightHintList()
        func item(_ id: Int, _ height: Double) -> Value {
            .record(["id": .int(id), "h": .double(height)])
        }
        rt.rowHeightHint = { _, value in
            guard case let .record(record) = value, let height = record["h"]?.asDouble else { return nil }
            return CGFloat(height)
        }
        let engine = LoomHostLayout(measurer: FixedMeasurer())
        func layout() {
            if rt.flush().needsLayout { engine.placePage(rt, in: CGSize(width: 320, height: 480), realizedRowsOnly: true) }
        }
        rt.set("items", .list((0..<100).map { item($0, 24) }))
        layout()
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        let last = try XCTUnwrap(rt.realize(list, row: 99))
        _ = rt.flush()
        engine.placePage(rt, in: CGSize(width: 320, height: 480), realizedRowsOnly: true)
        func verify(_ shift: CGFloat, file: StaticString = #filePath, line: UInt = #line) {
            layout()
            let expected = CGFloat(99 * 27) + shift
            XCTAssertEqual(list.rowOffsets[99], expected, file: file, line: line)
            XCTAssertEqual(last.children.first?.frame.minY, expected, file: file, line: line)
            XCTAssertEqual(rt.root.contentSize.height, expected + (list.rowCount == 100 ? 24 : 51), file: file, line: line)
        }
        verify(0)
        XCTAssertTrue(rt.applyListOps("items", [.patch(key: 1, fields: ["h": 24.25], at: 1)]))
        verify(0.25)
        let batch = (2...80).map { LoomListOp.update(key: .int($0), record: item($0, 24.25), at: $0) }
        XCTAssertTrue(rt.applyListOps("items", batch))
        verify(20)
        XCTAssertTrue(rt.applyListOps("items", (1...80).map { .update(key: .int($0), record: item($0, 24.5), at: $0) }))
        verify(40)
        XCTAssertTrue(rt.applyListOps("items", [
            .patch(key: 3, fields: ["h": 24.25], at: 3),
            .insert(at: 100, record: item(100, 24))
        ]))
        verify(39.75)
        rt.rowHeightHint = nil
        XCTAssertTrue(rt.applyListOps("items", [.patch(key: 81, fields: ["h": 25], at: 81)]))
        verify(39.75 - 24 + list.rowHeightEstimate)
        XCTAssertFalse(LoomRowGeometry.measured(list.rowHeights[81]))
        rt.rowHeightHint = { _, _ in 0 }
        XCTAssertTrue(rt.applyListOps("items", [.patch(key: 81, fields: ["h": 0], at: 81)]))
        verify(39.75 - 24)
        XCTAssertTrue(LoomRowGeometry.measured(list.rowHeights[81]))
    }

    func testSeparatedHeightHintsReflowAllChangedRowsInOneSnapshot() throws {
        let rt = try heightHintList()
        func item(_ id: Int, _ height: Int) -> Value {
            .record(["id": .int(id), "h": .int(height)])
        }
        rt.rowHeightHint = { _, value in
            guard case let .record(record) = value, let height = record["h"]?.asInt else { return nil }
            return CGFloat(height)
        }
        var items = (0..<100).map { item($0, 24) }
        let engine = LoomHostLayout(measurer: FixedMeasurer())
        func layout() {
            rt.set("items", .list(items))
            _ = rt.flush()
            engine.placePage(rt, in: CGSize(width: 320, height: 480), realizedRowsOnly: true)
        }
        layout()
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        let first = try XCTUnwrap(rt.realize(list, row: 0))
        let last = try XCTUnwrap(rt.realize(list, row: 99))
        layout()
        var expected = CGFloat(99 * 27)
        for indices in [[2, 7], [85, 92], [5, 95]] {
            for index in indices { items[index] = item(index, 48) }
            layout()
            for index in indices { XCTAssertEqual(list.rowHeightList[index], 48) }
            XCTAssertTrue(list.lazyRows?[0] === first)
            XCTAssertTrue(list.lazyRows?[99] === last)
            XCTAssertEqual(list.children.count, 2)
            expected += CGFloat(indices.count * 24)
            XCTAssertEqual(list.rowOffsets.last, expected)
            XCTAssertEqual(last.children.first?.frame.minY, expected)
        }
        items[30] = item(30, 72)
        items.insert(item(100, 24), at: 1)
        layout()
        expected += 48 + 27
        XCTAssertEqual(list.rowHeightList[31], 72)
        XCTAssertTrue(list.lazyRows?[100] === last)
        XCTAssertEqual(last.children.first?.frame.minY, expected)
        items[73] = item(72, 36)
        items.remove(at: 98)
        layout()
        expected += 12 - 27
        XCTAssertEqual(list.rowHeightList[73], 36)
        XCTAssertTrue(list.lazyRows?[99] === last)
        XCTAssertEqual(last.children.first?.frame.minY, expected)
    }

    private func unmountedLocals(_ runtime: LoomRustSession, _ list: Element, _ rows: Range<Int>) throws -> [[Value]] {
        try rows.clamped(to: 0..<list.rowCount).filter { !list.isLazyRowRealized($0) }.map { index in
            let row = try XCTUnwrap(runtime.realize(list, row: index))
            defer { runtime.unrealize(list, row: index) }
            return Array(row.locals)
        }
    }

    func testRowTextSourcesUseDisplayPositionsAndSkipRealizedRows() throws {
        let doc = try LoomCompiler.compile("""
        state items = []
        ScrollView { List { for item, i in items key item { Text(str(item)) } } }
        """)
        for items in [Value.int(5), .list((0..<5).map(Value.int))] {
            let rt = LoomRustSession(document: doc, initialState: ["items": items])
            let list = try XCTUnwrap(rt.lazyForEaches.first)
            XCTAssertTrue(rt.moveRow(list, from: 1, to: 3))
            _ = try XCTUnwrap(rt.realize(list, row: 2))
            let slots = rt.slots
            let source = try unmountedLocals(rt, list, 1..<4)
            XCTAssertEqual(source, [[.int(2), .int(1)], [.int(1), .int(3)]])
            XCTAssertEqual(slots, rt.slots)
            XCTAssertEqual(try unmountedLocals(rt, list, 4..<9), [[.int(4), .int(4)]])
            list.displayOrder = [1, 0]
            XCTAssertEqual(try unmountedLocals(rt, list, 1..<4), source)
            XCTAssertTrue(rt.moveRow(list, from: 3, to: 1))
            XCTAssertEqual(try unmountedLocals(rt, list, -2..<2), [[.int(0), .int(0)], [.int(1), .int(1)]])
            XCTAssertNil(list.displayOrder)
        }
    }

    func testRowTextSourcesStayWithinBothListSizesDuringAnInsert() throws {
        let rt = try loomRuntime("""
        state items = [10, 20, 30]
        ScrollView { List { for item in items key item { Text(str(item)) } } }
        """)
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        XCTAssertTrue(rt.applyListOps("items", [.insert(at: 1, record: .int(15))]))
        XCTAssertEqual(rt.listCount(of: "items"), 4)
        XCTAssertEqual(list.rowCount, 3)
        XCTAssertEqual(try unmountedLocals(rt, list, 2..<4), [[.int(20), .int(2)]])
        _ = rt.flush()
        XCTAssertEqual(try unmountedLocals(rt, list, 2..<4), [[.int(20), .int(2)], [.int(30), .int(3)]])
    }

    func testLazyMoveStopsAfterTheLastReusableRowIncludingDuplicateKeys() throws {
        let doc = try LoomCompiler.compile("""
        state items = []
        ScrollView { List { for item in items key item.id { Text(item.name) } } }
        """)
        func move(tailCount: Int) throws -> Int {
            let items = [record(7, "A"), record(5, "B"), record(5, "C"), record(9, "D")]
                + Array(repeating: record(5, "E"), count: tailCount)
            let rt = LoomRustSession(document: doc, initialState: ["items": .list(items)])
            let list = try XCTUnwrap(rt.lazyForEaches.first)
            let rows = try (0..<4).map { try XCTUnwrap(rt.realize(list, row: $0)) }
            _ = rt.flush()
            rt.rowHeightHint = { _, _ in 44 }
            let before = rt.stats.evaluations
            XCTAssertTrue(rt.moveRow(list, from: 0, to: 2))
            let evaluations = rt.stats.evaluations - before

            XCTAssertEqual(list.children.compactMap { $0.locals.last?.asInt }, Array(0...3))
            XCTAssertEqual(list.children.count, 4)
            let updated = try XCTUnwrap(list.lazyRows)
            for (index, previous) in [1, 2, 0, 3].enumerated() {
                XCTAssertTrue(updated[index] === rows[previous])
                XCTAssertEqual(updated[index]?.locals.last, .int(index))
            }
            XCTAssertNil(updated[4])
            XCTAssertEqual(list.rowHeightList.last, 44)
            XCTAssertEqual(rt.realize(list, row: 4)?.locals.dropLast().last, items[4])
            return evaluations
        }
        let short = try move(tailCount: 1)
        XCTAssertEqual(try move(tailCount: 1000), short)
    }

    func testLazyRowsKeepDuplicateOrderAcrossFullAndPartialChanges() throws {
        let doc = try LoomCompiler.compile("""
        state items = []
        ScrollView { List { for item in items key item { Text(str(item)) } } }
        """)
        let old = [0, 1, 2, 5, 7, 5, 7, 5, 5, 9, 10, 11]
        let new = [0, 1, 2, 7, 5, 7, 5, 7, 7, 9, 10, 11]
        let expected: [Int?] = [0, 1, 2, 4, 3, 6, 5, nil, nil, 9, 10, 11]
        for laidOut in [false, true] {
            let rt = LoomRustSession(document: doc, initialState: ["items": .list(old.map(Value.int))])
            let list = try XCTUnwrap(rt.lazyForEaches.first)
            let rows = try old.indices.map { try XCTUnwrap(rt.realize(list, row: $0)) }
            _ = rt.flush()
            if laidOut {
                LoomHostLayout(measurer: FixedMeasurer()).placePage(rt, in: CGSize(width: 320, height: 480))
            }
            XCTAssertEqual(list.offsetsValid, laidOut)
            let heights = old.indices.map { CGFloat(20 + $0) }
            list.rowHeights = heights
            rt.set("items", .list(new.map(Value.int)))
            _ = rt.flush()
            XCTAssertEqual(list.offsetsValid, laidOut)
            let updated = try XCTUnwrap(list.lazyRows)
            XCTAssertEqual(updated.count, expected.count)
            for (index, previous) in expected.enumerated() {
                if let previous {
                    XCTAssertTrue(updated[index] === rows[previous])
                    XCTAssertEqual(list.rowHeightList[index], heights[previous])
                    XCTAssertEqual(updated[index]?.locals.last, .int(index))
                } else {
                    XCTAssertNil(updated[index])
                    XCTAssertEqual(rt.realize(list, row: index)?.key, .int(new[index]))
                }
            }
            XCTAssertNil(rows[7].parent)
            XCTAssertNil(rows[8].parent)
        }
    }

    #if canImport(ObjectiveC)
    func testElementInstancesStaySmall() {
        XCTAssertLessThanOrEqual(class_getInstanceSize(Element.self), 600)
    }
    #endif
}
