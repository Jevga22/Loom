import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class HitThroughTests: LoomUITestCase {
    private func makeView(_ source: String) throws -> (LoomView, NSView, FlippedContainer) {
        let size = NSSize(width: 300, height: 200)
        let doc = try LoomCompiler.compile(source)
        let container = FlippedContainer(frame: NSRect(origin: .zero, size: size))
        let below = NSView(frame: container.bounds)
        container.addSubview(below)
        let view = LoomView(document: try Document(data: doc.encoded()), frame: container.bounds, trust: .app)
        view.backgroundToken = "clear"
        view.passesThroughUnpainted = true
        view.media = { _, _ in EmptyControl() }
        container.addSubview(view)
        keepWindow(container, deferred: true)
        view.updateNow()
        CATransaction.flush()
        return (view, below, container)
    }

    func testAHitThroughViewAndItsSubtreeLetClicksReachTheViewBelow() throws {
        let (view, below, container) = try makeView("""
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 40, height: 40).background("#ff0000").margin(leading: 10, top: 10).id("solid")
            Rect().frame(width: 40, height: 40).background("#00ff00").hitThrough().margin(leading: 60, top: 10).id("through")
            ZStack(alignment: .topLeading) {
                Rect().frame(width: 40, height: 40).background("#0000ff")
            }.hitThrough().margin(leading: 110, top: 10).id("group")
            Rect().frame(width: 40, height: 40).background("#ff00ff").hitThrough(false).margin(leading: 160, top: 10).id("off")
        }.frame(width: 300, height: 200)
        """)
        XCTAssertTrue(hit(container, CGPoint(x: 30, y: 30)) === view)
        XCTAssertTrue(hit(container, CGPoint(x: 80, y: 30)) === below)
        XCTAssertTrue(hit(container, CGPoint(x: 130, y: 30)) === below)
        XCTAssertTrue(hit(container, CGPoint(x: 180, y: 30)) === view)
        XCTAssertFalse(view.takesClick(at: CGPoint(x: 80, y: 30)))
        XCTAssertFalse(view.takesClick(at: CGPoint(x: 130, y: 30)))
        XCTAssertTrue(view.takesClick(at: CGPoint(x: 180, y: 30)))
    }
}
