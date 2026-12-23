import LoomCompiler
@testable import LoomCore
@testable import LoomUI
import XCTest

final class ScrollPauseTests: XCTestCase {
    private final class Measurer: TextMeasurer {
        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize { CGSize(width: 40, height: 10) }
        func imageSize(_ element: Element) -> CGSize { .zero }
    }

    private final class Page {
        let runtime: LoomRuntime
        private let engine = LayoutEngine(measurer: Measurer())
        var scroll: Element { runtime.root }

        init(_ kind: String = "", content: Int = 300) throws {
            runtime = LoomRuntime(document: try LoomCompiler.compile("""
            state length = \(content)
            ScrollView(\(kind)) { Rect().frame(width: length, height: length) }
            """), trust: .app)
            layout()
        }

        func layout() {
            _ = runtime.flush()
            engine.layout(runtime.root, in: CGSize(width: 100, height: 100))
        }

        func resize(_ length: Int) {
            runtime.set("length", .int(length))
            layout()
        }
    }

    func testAScrollMovesInsideItsContent() throws {
        let page = try Page("anchor: .bottom"), scroll = page.scroll
        XCTAssertEqual(scroll.maxScrollOffset, 200)
        scroll.scrollOffset.y = 0
        for (step, moves, offset, bottom) in [(50, true, 50, false), (-80, true, 0, false), (-1, false, 0, false), (199.4, true, 199.4, false),
                                              (0.1, true, 199.5, true), (90, true, 200, true), (3, false, 200, true), (-0.6, true, 199.4, false)] as [(CGFloat, Bool, CGFloat, Bool)] {
            XCTAssertEqual(scroll.moveScroll(by: step), moves, "\(step)")
            XCTAssertEqual(scroll.scrollOffset.y, offset, accuracy: 1e-9, "\(step)")
            XCTAssertEqual(scroll.sticksToBottom, bottom, "\(step)")
        }
        page.resize(80)
        scroll.scrollOffset.y = 5
        XCTAssertTrue(scroll.moveScroll(by: 5))
        XCTAssertEqual(scroll.scrollOffset.y, 0)
    }

    func testAScrollMayRestBeyondItsContent() throws {
        let scroll = try Page("anchor: .bottom").scroll
        for (offset, bottom) in [(-30, false), (120, false), (199.5, true), (260, true)] as [(CGFloat, Bool)] {
            scroll.settleScroll(at: offset)
            XCTAssertEqual(scroll.scrollOffset.y, offset)
            XCTAssertEqual(scroll.sticksToBottom, bottom, "\(offset)")
        }
    }

    func testAStripMovesInsideItsContent() throws {
        let page = try Page(".horizontal"), strip = page.scroll
        for (step, moves, offset) in [(50, true, 50), (-80, true, 0), (-1, false, 0), (500, true, 200), (1, false, 200)] as [(CGFloat, Bool, CGFloat)] {
            XCTAssertEqual(strip.moveStrip(by: step), moves, "\(step)")
            XCTAssertEqual(strip.scrollOffset, CGPoint(x: offset, y: 0), "\(step)")
        }
        page.resize(60)
        strip.scrollOffset.x = 5
        XCTAssertTrue(strip.moveStrip(by: 10))
        XCTAssertEqual(strip.scrollOffset.x, 0)
    }

    func testAScrollIsCaughtWhereItIsSeen() throws {
        let scroll = try Page().scroll
        scroll.scrollOffset.y = 100
        for (residual, offset, overshoot) in [(0, 100, nil), (-40, 60, nil), (90, 190, nil), (150, 200, -50), (-120, 0, 20), (100.01, 200, nil), (100.02, 200, -0.02)] as [(CGFloat, CGFloat, CGFloat?)] {
            let caught = LoomCaughtScroll(scroll, residual: residual)
            XCTAssertEqual(caught.offset, offset, "\(residual)")
            XCTAssertEqual(caught.overshoot == nil, overshoot == nil, "\(residual)")
            XCTAssertEqual(caught.overshoot ?? 0, overshoot ?? 0, accuracy: 1e-9, "\(residual)")
        }
        XCTAssertEqual(scroll.scrollOffset.y, 100)
    }

    func testAPausedScrollGoesOnToItsTargetInTheTimeThatIsLeft() throws {
        let page = try Page(content: 500), scroll = page.scroll
        scroll.scrollOffset.y = 60
        let paused = LoomPausedScroll(scroll, endsAtBottom: false, target: 150, end: 10)
        XCTAssertEqual(paused.next(at: 9), .fly(to: 150, duration: 1))
        XCTAssertEqual(paused.next(at: 9.5), .fly(to: 150, duration: 0.5))
        XCTAssertEqual(paused.next(at: 9.9995), .jump(to: 150))
        XCTAssertEqual(paused.next(at: 11), .jump(to: 150))
        scroll.scrollOffset.y = 95
        XCTAssertEqual(paused.destination, 185)
        XCTAssertEqual(paused.next(at: 8), .fly(to: 185, duration: 2))
        scroll.scrollOffset.y = 395
        XCTAssertEqual(paused.destination, 400)
        page.resize(250)
        scroll.scrollOffset.y = 60
        XCTAssertEqual(paused.next(at: 8), .fly(to: 150, duration: 2))
        page.resize(130)
        XCTAssertEqual(paused.next(at: 8), .stay)
        scroll.scrollOffset.y = 10
        XCTAssertEqual(paused.next(at: 8), .fly(to: 30, duration: 2))
        scroll.scrollOffset.y = -200
        XCTAssertEqual(paused.destination, 0)
    }

    func testAPausedScrollToTheBottomFollowsTheContent() throws {
        let page = try Page("anchor: .bottom"), scroll = page.scroll
        scroll.scrollOffset.y = 60
        let paused = LoomPausedScroll(scroll, endsAtBottom: true, target: 200, end: 10)
        XCTAssertEqual(paused.next(at: 9), .fly(to: 200, duration: 1))
        page.resize(420)
        scroll.scrollOffset.y = 90
        XCTAssertEqual(paused.next(at: 9), .fly(to: 320, duration: 1))
        page.resize(90)
        XCTAssertEqual(paused.destination, 0)
    }

    func testAScrollThatArrivedStays() throws {
        let scroll = try Page("anchor: .bottom").scroll
        scroll.scrollOffset.y = 150
        for (target, stays) in [(150, true), (150.01, true), (149.99, true), (150.02, false), (149, false)] as [(CGFloat, Bool)] {
            XCTAssertEqual(LoomPausedScroll(scroll, endsAtBottom: false, target: target, end: 10).next(at: 0) == .stay, stays, "\(target)")
        }
        for (offset, endsAtBottom, bottom) in [(150, false, false), (199.4, false, false), (199.5, false, true), (150, true, true)] as [(CGFloat, Bool, Bool)] {
            scroll.scrollOffset.y = offset
            scroll.sticksToBottom = !bottom
            LoomPausedScroll(scroll, endsAtBottom: endsAtBottom, target: offset, end: 10).settle()
            XCTAssertEqual(scroll.sticksToBottom, bottom, "\(offset)")
            XCTAssertEqual(scroll.scrollOffset.y, offset)
        }
    }
}
