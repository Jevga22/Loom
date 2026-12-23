import XCTest
@testable import LoomUI

final class ModalContextPolicyTests: XCTestCase {
    func testNestedSourcesRestoreAfterThrowAndHostsStayWeak() throws {
        enum Stop: Error { case now }
        final class View: NSObject {}
        let context = ModalContextPolicy<View>()
        let outer = View()
        try context.withSource({ outer }) {
            context.withSource(host: NSObject()) { XCTAssertTrue(context.current?() === outer) }
            context.withSource(host: nil) { XCTAssertTrue(context.current?() === outer) }
            XCTAssertThrowsError(try context.withSource(nil) {
                XCTAssertNil(context.current)
                throw Stop.now
            } as Void)
            XCTAssertTrue(context.current?() === outer)
        }
        XCTAssertNil(context.current)
        var view: View? = View()
        let source = context.withSource(host: view) { context.current }
        XCTAssertTrue(source?() === view)
        view = nil
        XCTAssertNil(source?())
    }

    func testAnchorSelectionAndWindowConversions() {
        typealias Anchor = InteractionContentAnchor
        XCTAssertNil(Anchor.child(-1, in: [1]))
        XCTAssertEqual(Anchor.child(1, in: [1, 2]), 2)
        XCTAssertNil(Anchor.child(2, in: [1, 2]))
        let rect = CGRect(x: 1, y: 2, width: 3, height: 4)
        XCTAssertNil(Anchor.resolve(in: nil as Int?, rect: rect) { _, _ in XCTFail(); return rect })
        XCTAssertNil(Anchor.resolve(in: 1, rect: .zero) { _, _ in XCTFail(); return rect })
        XCTAssertNil(Anchor.resolve(in: 1, rect: rect) { _, _ in .null })
        XCTAssertEqual(Anchor.resolve(in: 1, rect: rect) { _, r in r }, rect)
        XCTAssertNil(Anchor.frame(in: 1) { _ in .zero })
    }

    func testAnyObjectCanBeASource() {
        final class View {}
        let context = ModalContextPolicy<AnyObject>()
        let view = View()
        context.withSource(host: view) {
            XCTAssertTrue(context.current?() === view)
            context.withSource(host: nil) { XCTAssertTrue(context.current?() === view) }
        }
        XCTAssertNil(context.current)
    }
}
