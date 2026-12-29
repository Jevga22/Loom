import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class LoopKeyDefaultTests: XCTestCase {
    private func loop(_ runtime: LoomRustSession) -> Element? {
        var found: Element?
        runtime.root.forEachDescendant { if found == nil, $0.kind == .forEach { found = $0 } }
        return found
    }

    func testRecordsWithAnIdKeepTheirRowsWhenOtherFieldsChange() throws {
        let rt = try runtime("""
        state marks = []
        ZStack { for m in marks { Rect().frame(width: 4, height: 4).offset(x: m.x, y: 0).animation(0.2) } }
        """)
        rt.set("marks", .list([recordValue(["id": .int(7), "x": .double(1)]), recordValue(["id": .int(9), "x": .double(2)])]))
        _ = rt.flush()
        let before = loop(rt)?.children ?? []
        XCTAssertEqual(before.map(\.key), [.int(7), .int(9)])
        rt.set("marks", .list([recordValue(["id": .int(9), "x": .double(5)]), recordValue(["id": .int(7), "x": .double(3)])]))
        _ = rt.flush()
        let after = loop(rt)?.children ?? []
        XCTAssertEqual(after.count, 2)
        XCTAssertTrue(after[0] === before[1])
        XCTAssertTrue(after[1] === before[0])
    }

    func testEagerReorderConsumesRepeatedKeysInOriginalOrder() throws {
        let rt = try runtime("""
        state items = []
        VStack { for item in items key item { Text(item) } }
        """)
        func update(_ keys: [Int]) throws -> [Element] {
            rt.set("items", .list(keys.map(Value.int)))
            _ = rt.flush()
            let rows = try XCTUnwrap(loop(rt)).children
            XCTAssertEqual(rows.map(\.key), keys.map(Value.int))
            return rows
        }

        let original = try update([9, 1, 2, 1, 3, 1, 2])
        let moved = try update([9, 2, 1, 1, 2, 2])
        for (i, old) in [0, 2, 1, 3, 6].enumerated() {
            XCTAssertTrue(moved[i] === original[old])
        }
        XCTAssertFalse(original.contains { $0 === moved[5] })
        XCTAssertNil(original[4].parent)
        XCTAssertNil(original[5].parent)

        let appended = try update([9, 2, 1, 1, 2, 2, 7])
        XCTAssertTrue(zip(moved, appended).allSatisfy { $0 === $1 })
        let trimmed = try update([9])
        XCTAssertTrue(trimmed.first === original.first)
        XCTAssertTrue(appended.dropFirst().allSatisfy { $0.parent == nil })
    }

    func testRecordsWithoutAnIdAreKeyedByPositionAndUpdateInPlace() throws {
        let rt = try runtime("""
        state marks = []
        ZStack { for m in marks { Image(m.n).frame(width: 4, height: 4).offset(x: m.x, y: m.y) } }
        """)
        rt.set("marks", .list([recordValue(["n": .string("a"), "x": .double(1), "y": .double(0)])]))
        _ = rt.flush()
        let before = loop(rt)?.children ?? []
        XCTAssertEqual(before.map(\.key), [.int(0)])
        rt.set("marks", .list([recordValue(["n": .string("a"), "x": .double(10), "y": .double(4)])]))
        _ = rt.flush()
        let after = loop(rt)?.children ?? []
        XCTAssertEqual(after.count, 1)
        XCTAssertTrue(after[0] === before[0])
    }

    func testScalarsAreKeyedByPosition() throws {
        let rt = try runtime("""
        state names = []
        VStack { for name in names { Text(name) } }
        """)
        rt.set("names", .list([.string("a"), .string("b")]))
        _ = rt.flush()
        let before = loop(rt)?.children ?? []
        rt.set("names", .list([.string("c"), .string("b")]))
        _ = rt.flush()
        let after = loop(rt)?.children ?? []
        XCTAssertEqual(after.map(\.key), [.int(0), .int(1)])
        XCTAssertTrue(after[0] === before[0])
        XCTAssertTrue(after[1] === before[1])
    }

    func testReorderableLoopsFallBackToTheValueNotThePosition() throws {
        let rt = try runtime("""
        state tabs = []
        HStack { for t in tabs { Text(t.title) }.onMove { tabs = tabs } }
        """)
        rt.set("tabs", .list([recordValue(["title": .string("A")]), recordValue(["title": .string("B")])]))
        _ = rt.flush()
        let before = loop(rt)?.children ?? []
        rt.set("tabs", .list([recordValue(["title": .string("B")]), recordValue(["title": .string("A")])]))
        _ = rt.flush()
        let after = loop(rt)?.children ?? []
        XCTAssertTrue(after[0] === before[1])
        XCTAssertTrue(after[1] === before[0])
    }
}
