import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class ChangedRowKeysTests: XCTestCase {
    private func folders(_ order: String) -> Value {
        .list(order.map { .record(["id": .string(String($0)), "n": 0]) })
    }

    private func folderList(lazy: Bool) throws -> (LoomRustSession, Element) {
        let rows = "for i in range(count(folders)) key folders[i].id { Text(folders[i].id + str(folders[i].n)) }.onMove { log = from }"
        let runtime = LoomRustSession(document: try LoomCompiler.compile("""
        state folders = []
        state log = 0
        \(lazy ? "ScrollView { List { \(rows) } }" : "VStack { \(rows) }")
        """), initialState: ["folders": folders("abcdefgh")], trust: .app)
        return (runtime, try XCTUnwrap(lazy ? runtime.lazyForEaches.first : runtime.root.children.first))
    }

    private func shown(_ runtime: LoomRustSession, _ list: Element) throws -> String {
        let rows = list.isLazy ? try (0..<list.rowCount).map { try XCTUnwrap(runtime.realize(list, row: $0)) } : list.children
        return rows.flatMap(texts).compactMap(\.first).map(String.init).joined()
    }

    func testAMoveIsNotAppliedTwiceWhenTheRecordsAreAlreadyOnTheirWay() throws {
        for lazy in [false, true] {
            let (runtime, list) = try folderList(lazy: lazy)
            _ = try shown(runtime, list)
            _ = runtime.flush()
            runtime.set("folders", folders("bcadefgh"))
            XCTAssertTrue(runtime.moveRow(list, from: 0, to: 2))
            _ = runtime.flush()
            XCTAssertEqual(try shown(runtime, list), "bcadefgh", "lazy \(lazy)")
        }
    }
}
