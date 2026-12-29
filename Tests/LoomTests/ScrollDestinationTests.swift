import Foundation
import LoomCompiler
import LoomCore
import XCTest

final class ScrollDestinationTests: XCTestCase {
    private struct Page {
        let session: LoomLayoutSession

        init(_ source: String, rightToLeft: Bool) throws {
            session = LoomLayoutSession(document: try LoomCompiler.compile(source), measurer: ZeroMeasurer())
            session.engine.rightToLeft = rightToLeft
            _ = session.layout(in: CGSize(width: 200, height: 200))
        }

        func element(_ id: String) throws -> Element { try XCTUnwrap(session.runtime.root.style.id == id ? session.runtime.root : session.runtime.root.descendant(id: id), id) }
    }

    func testActionTableAndTargetResolutionSkipHiddenAncestors() throws {
        XCTAssertEqual(Set(LoomScrollRequest.actions.keys), ["scroll.to", "scroll.by", "scroll.toOffset", "scroll.reveal"])
        XCTAssertEqual(LoomScrollRequest.actions["scroll.to"]?([.string("list"), .string("bottom"), .bool(false)]),
                       LoomScrollRequest(id: "list", target: .anchor("bottom", offset: 0), animated: false))
        let page = try Page("""
        ScrollView {
            VStack(spacing: 0) {
                VStack(spacing: 0) {
                    Rect().frame(width: 200, height: 40).id("nested")
                }.hidden(true)
                Rect().frame(width: 200, height: 40).id("shown")
            }
        }.fillWidth().fillHeight().id("list")
        """, rightToLeft: false)
        let nested = try page.element("nested")
        let shown = try page.element("shown")
        let request = LoomScrollRequest(id: "nested", target: .anchor("top", offset: 0), animated: true)
        XCTAssertNil(request.resolveTarget(in: page.session.runtime, find: { $0 == "nested" ? nested : nil }, onRealized: { _ in }))
        let shownRequest = LoomScrollRequest(id: "shown", target: .anchor("top", offset: 0), animated: true)
        XCTAssertTrue(shownRequest.resolveTarget(in: page.session.runtime, find: { $0 == "shown" ? shown : nil }, onRealized: { _ in }) === shown)
    }
}
