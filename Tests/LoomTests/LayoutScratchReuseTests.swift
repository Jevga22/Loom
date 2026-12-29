import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomGeometry

final class LayoutScratchReuseTests: XCTestCase {
    private final class FixedMeasurer: TextMeasurer {
        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize {
            let text = element.textRuns.string
            let width = min(maxWidth, CGFloat(max(8, text.count * 7)))
            let lines = max(1, Int((CGFloat(max(8, text.count * 7)) / max(1, maxWidth)).rounded(.up)))
            return CGSize(width: width, height: CGFloat(lines) * 18)
        }

        func firstBaseline(_ element: Element) -> CGFloat? {
            return 14
        }

        func imageSize(_ element: Element) -> CGSize {
            return CGSize(width: 24, height: 24)
        }
    }

    func testOrderRealizedRowsSortsOutOfOrderChildrenAndKeepsSortedOnes() throws {
        let doc = try LoomCompiler.compile("""
        state items = [["id": 1], ["id": 2], ["id": 3], ["id": 4]]
        List {
            for item in items key item.id {
                Text(str(item.id))
            }
        }
        """)
        let session = LoomLayoutSession(document: doc, measurer: FixedMeasurer(), visibleRowsOnly: true)
        _ = session.layout(in: CGSize(width: 300, height: 200))
        let rows = try XCTUnwrap(session.runtime.lazyForEaches.first)
        XCTAssertEqual(rows.storedChildren.compactMap { $0.locals.last?.asInt }, [0, 1, 2, 3])
        rows.storedChildren.reverse()
        _ = session.layout(in: CGSize(width: 300, height: 200))
        XCTAssertEqual(rows.storedChildren.compactMap { $0.locals.last?.asInt }, [0, 1, 2, 3])
    }

    func testBandedStackReuseClearsStaleDeferredFlags() throws {
        let runtime = try loomRuntime("""
        ScrollView {
            VStack(spacing: 4) {
                for i in range(0, 40) key i {
                    Text("Row " + str(i)).height(30)
                }
            }
        }
        """)
        let engine = LoomHostLayout(measurer: FixedMeasurer())
        engine.visibleResizeOnly = true
        engine.placePage(runtime, in: CGSize(width: 320, height: 180), realizedRowsOnly: true)
        let scroll = try XCTUnwrap(runtime.root.kind == .scroll ? runtime.root : runtime.root.children.first { $0.kind == .scroll })
        scroll.scrollOffset.y = 600
        runtime.root.invalidateSubtreeLayout()
        engine.placePage(runtime, in: CGSize(width: 320, height: 180), realizedRowsOnly: true)
        scroll.scrollOffset.y = 0
        runtime.root.invalidateSubtreeLayout()
        engine.placePage(runtime, in: CGSize(width: 320, height: 180), realizedRowsOnly: true)
        let stack = try XCTUnwrap(scroll.layoutChildren.first)
        XCTAssertEqual(stack.layoutChildren.count, 40)
        XCTAssertFalse(stack.layoutChildren[0].needsLayout)
    }
}
