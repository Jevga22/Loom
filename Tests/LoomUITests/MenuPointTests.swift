import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@_spi(LoomTools) @testable import LoomUI

final class MenuPointTests: XCTestCase {

    func testMenuReceivesThePointer() throws {
        let view = try make("""
        state at = [0, 0, 0, 0]
        state x = 7
        state hits = 0
        VStack(spacing: 0) {
            Rect().frame(height: 100).fillWidth()
            Rect().frame(height: 60).fillWidth().onMenu { at = [x, y, rootX, rootY] }.id("row")
            Rect().frame(height: 60).fillWidth().onMenu { hits += 1 }.id("plain")
            Rect().frame(height: 60).fillWidth().onMenu { hits += 1 }.id("clear").opacity(0)
        }
        """)
        let row = try XCTUnwrap(view.element(id: "row"))
        XCTAssertTrue(row.style.menuPoint)
        XCTAssertFalse(try XCTUnwrap(view.element(id: "plain")).style.menuPoint)
        XCTAssertTrue(view.automationMenu(row, at: CGPoint(x: 30, y: 12)))
        view.updateNow()
        let frame = view.absoluteFrame(row)
        XCTAssertEqual(slot(view, "at"), .list([.int(7), .double(12), .double(Double(frame.minX + 30)), .double(Double(frame.minY + 12))]))
        XCTAssertTrue(view.automationMenu(try XCTUnwrap(view.element(id: "plain"))))
        XCTAssertFalse(view.automationMenu(try XCTUnwrap(view.element(id: "clear"))))
        view.updateNow()
        XCTAssertEqual(slot(view, "hits").asInt, 1)
    }

    func testADisabledViewOpensNoMenu() throws {
        let view = try make("""
        state log = []
        state off = true
        VStack {
            Rect().frame(width: 100, height: 40).onMenu { log = log + ["row"] }.disabled(off).id("row")
        }.onMenu { log = log + ["page"] }
        """)
        let row = try XCTUnwrap(view.element(id: "row"))
        let frame = view.rect(of: row)
        func rightClick() throws {
            let point = view.convert(CGPoint(x: frame.midX, y: frame.midY), to: nil)
            view.rightMouseDown(with: try XCTUnwrap(NSEvent.mouseEvent(with: .rightMouseDown, location: point, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)))
            view.updateNow()
        }
        try rightClick()
        XCTAssertEqual(slot(view, "log"), .list([.string("page")]))
        XCTAssertFalse(row.menuOwner === row)
        view.runtime.set("off", .bool(false))
        view.updateNow()
        try rightClick()
        XCTAssertEqual(slot(view, "log"), .list([.string("page"), .string("row")]))
        XCTAssertTrue(row.menuOwner === row)
    }
}
