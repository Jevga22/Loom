@testable import LoomDesktop
import LoomCompiler
import LoomCore
import XCTest

final class ScrollActionsTests: XCTestCase {
    private let size = CGSize(width: 180, height: 100)

    private func open(_ source: String, rtl: Bool = false) throws -> Screen {
        let document = try LoomCompiler.compile("import scroll\n" + source)
        let screen = try Screen(document: document, title: "", size: size, state: [:], rightToLeft: rtl)
        screen.frame(size, scale: 1, time: 0)
        return screen
    }

    private func find(_ screen: Screen, _ id: String) -> Element? {
        if screen.runtime.root.style.id == id { return screen.runtime.root }
        var found: Element?
        screen.runtime.root.forEachDescendant { if $0.style.id == id { found = $0 } }
        return found
    }

    func testHidingTargetStopsAnAnimatedScroll() throws {
        let screen = try open("""
        state gone = false
        ScrollView { VStack(spacing: 0) {
            Rect().frame(height: 300)
            Rect().frame(height: 20).id("target").hidden(gone)
            Rect().frame(height: 300)
        } }.id("list")
        on go() { scroll.to("target", "center") }
        on hide() { gone = true }
        """)
        let list = try XCTUnwrap(find(screen, "list"))
        XCTAssertTrue(screen.runtime.handle("go", []))
        screen.frame(size, scale: 1, time: 1)
        screen.frame(size, scale: 1, time: 1.1)
        let offset = list.scrollOffset.y
        XCTAssertGreaterThan(offset, 0)
        XCTAssertTrue(screen.runtime.handle("hide", []))
        screen.frame(size, scale: 1, time: 1.4)
        XCTAssertEqual(list.scrollOffset.y, offset, accuracy: 1)
    }

    func testScrollIgnoresTargetInsideHiddenContainer() throws {
        let screen = try open("""
        ScrollView { VStack(spacing: 0) {
            Rect().frame(height: 300)
            VStack { Rect().frame(height: 20).id("target") }.hidden(true)
            Rect().frame(height: 300)
        } }.id("list")
        on go() { scroll.to("target", "center", false) }
        """)
        let list = try XCTUnwrap(find(screen, "list"))
        XCTAssertNotNil(find(screen, "target"))
        XCTAssertTrue(screen.runtime.handle("go", []))
        screen.frame(size, scale: 1, time: 1)
        XCTAssertEqual(list.scrollOffset.y, 0)
    }

    func testScrollToAnUnselectedPage() throws {
        let screen = try open("""
        state page = 0
        Pager(selection: $page) {
            Rect()
            Rect().id("second")
        }.id("pager")
        on go() { scroll.to("second", "center", false) }
        """)
        let pager = try XCTUnwrap(find(screen, "pager"))
        XCTAssertTrue(screen.runtime.handle("go", []))
        screen.frame(size, scale: 1, time: 1)
        XCTAssertEqual(pager.scrollOffset.x, size.width, accuracy: 1)
    }

    private func movingList() throws -> (Screen, Element, CGFloat) {
        let screen = try open("""
        ScrollView { Rect().frame(height: 800) }.id("list")
        on go() { scroll.toOffset("list", 400, true) }
        """)
        let list = try XCTUnwrap(find(screen, "list"))
        XCTAssertTrue(screen.runtime.handle("go", []))
        screen.frame(size, scale: 1, time: 1)
        screen.frame(size, scale: 1, time: 1.1)
        let moving = list.scrollOffset.y
        XCTAssertGreaterThan(moving, 0)
        return (screen, list, moving)
    }

    func testGrabbingTheThumbStopsProgrammaticScrollingWithoutDragging() throws {
        let (screen, list, moving) = try movingList()
        let knob = try XCTUnwrap(ScrollBar.Track(list)).knob
        let point = CGPoint(x: knob.midX, y: knob.midY)
        screen.down(point, button: 0, clicks: 1, modifiers: 0)
        XCTAssertTrue(screen.bar.held === list)
        screen.up(point, button: 0, clicks: 1, modifiers: 0)
        screen.frame(size, scale: 1, time: 1.4)
        XCTAssertEqual(list.scrollOffset.y, moving, accuracy: 1)
    }

    func testNavigationKeysInterruptProgrammaticScrolling() throws {
        for key in ["home", "end", "up", "down", "pageup", "pagedown"] {
            let (screen, list, moving) = try movingList()
            screen.key(key, modifiers: 0)
            let requested = list.scrollOffset.y
            XCTAssertNotEqual(requested, moving, key)
            screen.frame(size, scale: 1, time: 1.4)
            XCTAssertEqual(list.scrollOffset.y, requested, accuracy: 1, key)
        }
    }

    func testScrollToRealizesAndCentersALazyRow() throws {
        let screen = try open("""
        ScrollView {
            List(spacing: 0) { for i in range(100) key i {
                Text("Row \\(i)").frame(height: 30).id("row-\\(i)")
            } }
        }.id("list")
        on go() { scroll.to("row-60", "center") }
        """)
        let list = try XCTUnwrap(find(screen, "list"))
        XCTAssertNil(find(screen, "row-60"))
        XCTAssertTrue(screen.runtime.handle("go", []))
        screen.frame(size, scale: 1, time: 1)
        screen.frame(size, scale: 1, time: 1.15)
        XCTAssertGreaterThan(list.scrollOffset.y, 0)
        XCTAssertLessThan(list.scrollOffset.y, 1765)
        screen.frame(size, scale: 1, time: 1.4)
        let row = try XCTUnwrap(find(screen, "row-60"))
        XCTAssertEqual(screen.window(row).bounds(CGRect(origin: .zero, size: row.frame.size)).midY, 50, accuracy: 1)
    }

    func testCenterSurvivesMeasuringTallerRowsNearTheTarget() throws {
        for animated in [true, false] {
            let screen = try open("""
            ScrollView {
                List(spacing: 0) { for i in range(100) key i {
                    Text("Row \\(i)").frame(height: i < 10 ? 24 : 70).id("row-\\(i)")
                } }
            }.id("list")
            on go() { scroll.to("row-60", "center", \(animated)) }
            """)
            XCTAssertTrue(screen.runtime.handle("go", []))
            screen.frame(size, scale: 1, time: 1)
            if animated {
                screen.frame(size, scale: 1, time: 1.15)
                screen.frame(size, scale: 1, time: 1.4)
            }
            screen.frame(size, scale: 1, time: 2)
            let row = try XCTUnwrap(find(screen, "row-60"))
            let frame = screen.window(row).bounds(CGRect(origin: .zero, size: row.frame.size))
            XCTAssertEqual(frame.midY, size.height / 2, accuracy: 1, "animated: \(animated)")
        }
    }

    func testOffsetsRevealAndEdges() throws {
        let screen = try open("""
        ScrollView { VStack(spacing: 0) {
            Rect().frame(height: 300)
            Rect().frame(height: 20).id("target")
            Rect().frame(height: 300)
        } }.id("list")
        on shift() { scroll.toOffset("list", 100, false); scroll.by("list", 30, false) }
        on show() { scroll.reveal("target", 10, false) }
        on bottom() { scroll.to("list", "bottom", false) }
        """)
        let list = try XCTUnwrap(find(screen, "list"))
        for (i, step) in [("shift", 130), ("show", 290), ("show", 290), ("bottom", 520)].enumerated() {
            XCTAssertTrue(screen.runtime.handle(step.0, []))
            screen.frame(size, scale: 1, time: Double(i + 1))
            XCTAssertEqual(list.scrollOffset.y, CGFloat(step.1), accuracy: 1)
        }
    }

    func testHorizontalOffsetsAreMeasuredFromTheLeadingEdge() throws {
        let screen = try open("""
        ScrollView(.horizontal) { HStack { Rect().frame(width: 1000, height: 30) } }.id("strip")
        on move() { scroll.toOffset("strip", 80, false); scroll.by("strip", 30, false) }
        """, rtl: true)
        let strip = try XCTUnwrap(find(screen, "strip"))
        XCTAssertTrue(screen.runtime.handle("move", []))
        screen.frame(size, scale: 1, time: 1)
        XCTAssertEqual(strip.scrollOffset.x, 710, accuracy: 1)
    }

    func testPointerScrollCancelsMotion() throws {
        let screen = try open("""
        ScrollView { VStack { Rect().frame(height: 1000) } }.id("list")
        on move() { scroll.to("list", "bottom") }
        """)
        let list = try XCTUnwrap(find(screen, "list"))
        XCTAssertTrue(screen.runtime.handle("move", []))
        screen.frame(size, scale: 1, time: 1)
        screen.apply(ScrollStep(targetID: "list", axis: .vertical, newOffset: 32, consumed: 32), to: list)
        screen.frame(size, scale: 1, time: 2)
        XCTAssertEqual(list.scrollOffset.y, 32)
    }

    func testHorizontalOffsetsAndInterruption() throws {
        let screen = try open("""
        ScrollView(.horizontal) { HStack { Rect().frame(width: 1000, height: 30) } }.id("strip")
        on move() { scroll.toOffset("strip", 600) }
        on stop() { scroll.toOffset("strip", 30, false); scroll.by("strip", -50, false) }
        """)
        let strip = try XCTUnwrap(find(screen, "strip"))
        XCTAssertTrue(screen.runtime.handle("move", []))
        screen.frame(size, scale: 1, time: 1)
        screen.frame(size, scale: 1, time: 1.1)
        XCTAssertGreaterThan(strip.scrollOffset.x, 0)
        XCTAssertTrue(screen.runtime.handle("stop", []))
        screen.frame(size, scale: 1, time: 1.2)
        screen.frame(size, scale: 1, time: 2)
        XCTAssertEqual(strip.scrollOffset.x, 0)
    }
}
