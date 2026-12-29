import LoomCompiler
@testable import LoomCore
@testable import LoomUI
import XCTest

final class RenderCullingTests: XCTestCase {
    private var session: LoomLayoutSession!

    private func load(_ source: String) throws {
        session = LoomLayoutSession(document: try LoomCompiler.compile(source), measurer: ZeroTextMeasurer(), visibleRowsOnly: true)
        for rows in session.runtime.lazyForEaches { for index in 0..<rows.rowCount { session.runtime.realize(rows, row: index) } }
        _ = session.runtime.flush()
        session.engine.placePage(session.runtime, in: CGSize(width: 200, height: 400), realizedRowsOnly: true)
    }

    private func view(_ id: String) throws -> Element {
        let root = try XCTUnwrap(session.runtime.root)
        return try XCTUnwrap(root.style.id == id ? root : root.descendant(id: id), id)
    }

    func testAControlThatAppearsInsideALayoutBoundaryIsSeenFromAbove() throws {
        try load("""
        state on = false
        VStack {
            HStack {
                VStack { if on { Toggle(value: false) } else { Rect().frame(width: 20, height: 20) } }.frame(width: 60, height: 40).id("box")
            }.id("row")
        }
        """)
        let row = try view("row")
        for on in [false, true, false] {
            session.runtime.set("on", .bool(on))
            _ = session.runtime.flush()
            var toggles = 0
            session.runtime.root.forEachDescendant { if $0.kind == .toggle { toggles += 1 } }
            XCTAssertEqual(toggles, on ? 1 : 0)
            XCTAssertEqual(Flattener.hasFlatKinds(row), !on)
            session.engine.placePage(session.runtime, in: CGSize(width: 200, height: 400), realizedRowsOnly: true)
        }
    }

    func testTransformedContentDoesNotDrawInFrame() {
        let moved = Element(node: 0, kind: .rect)
        XCTAssertTrue(moved.storedStyle.drawsInFrame)
        moved.storedStyle.rotation = 3
        XCTAssertFalse(moved.storedStyle.drawsInFrame)
    }

    func testPackedFlagsRemainIndependentUntilInvalidation() {
        let row = Element(node: 0, kind: .vstack)
        row.cullPlain = 0x2001
        row.flatKinds = 2
        XCTAssertEqual(row.cullPlain, 0x2001)
        XCTAssertEqual(row.flatKinds, 2)
        row.cullPlain = 2
        XCTAssertEqual(row.cullPlain, 2)
        XCTAssertEqual(row.flatKinds, 2)
        row.cullPlain = 0
        XCTAssertEqual(row.flatKinds, 0)
    }
}
