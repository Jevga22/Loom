import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class LazyAppearanceTests: LoomUITestCase {
    private func makeView() throws -> LoomView {
        return shown(try loomView(Self.fixture("platform-scroll-appearance"), width: 300, height: 300, encoded: true))
    }

    private func ints(_ view: LoomView, _ name: String) -> [Int] {
        if case let .list(items)? = view.runtime.value(of: name) { return items.compactMap { $0.asInt } }
        return []
    }

    func testAnUnrealizedItemDisappearsAndAppearsAgainWhenRealized() throws {
        let view = try makeView()
        let grid = try XCTUnwrap(view.runtime.lazyForEaches.first)
        let count = ints(view, "appeared").count
        view.runtime.unrealize(grid, row: 0)
        view.flushLazyAppearances()
        XCTAssertEqual(ints(view, "disappeared"), [0])
        view.runtime.realize(grid, row: 0)
        view.flushLazyAppearances()
        XCTAssertEqual(ints(view, "appeared").count, count + 1)
        XCTAssertEqual(ints(view, "appeared").last, 0)
    }

    func testRowsSharingAKeyAppearOnce() throws {
        let view = try loomView(Self.fixture("lazy-keyed-appearance"), width: 300, height: 300, encoded: true)
        shown(view)
        XCTAssertEqual(ints(view, "appeared"), [0, 1, 2])
        view.runtime.set("items", .list([0, 0, 1].map { .int($0) }))
        view.updateNow()
        XCTAssertEqual(ints(view, "appeared"), [0, 1, 2])
        XCTAssertEqual(ints(view, "disappeared"), [2])
    }
}

final class ViewAppearanceTests: XCTestCase {
    func testAppearanceHandlersAreFoundOncePerDocument() throws {
        let plain = try LoomCompiler.compile("state rows = []\nVStack { for r in rows key r { Text(\"\\(r)\") } }")
        for _ in 0..<3 {
            let view = LoomView(document: plain, frame: NSRect(x: 0, y: 0, width: 200, height: 200))
            view.updateNow()
            XCTAssertNil(view.activeLazyAppearances)
        }
        XCTAssertEqual(plain.usedPropScans, 1)

        let watched = try LoomCompiler.compile("state log = []\nVStack { Text(\"a\").onAppear { log = log + [\"in\"] }.id(\"a\") }")
        for _ in 0..<2 {
            let view = LoomView(document: watched, frame: NSRect(x: 0, y: 0, width: 200, height: 200))
            view.updateNow()
            XCTAssertNotNil(view.activeLazyAppearances)
            XCTAssertEqual((view.runtime.value(of: "log")?.asList ?? []).map { $0.text }, ["in"])
        }
        XCTAssertEqual(watched.usedPropScans, 1)
    }
}
