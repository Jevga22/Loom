@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class PagerTests: ScreenTestCase {
    func testAReopenedSessionDoesNotUseThePreviousPagesFrames() throws {
        let size = CGSize(width: 200, height: 140)
        let screen = try open("state selected = 1\nPager(selection: $selected) { Rect(); Rect() }", size: size)
        screen.frame(size, scale: 1, time: 0)
        let old = try XCTUnwrap(screen.hostedPage)
        let handle = try XCTUnwrap(old.handle)
        screen.runtime.trust = screen.runtime.trust == .app ? .user : .app
        XCTAssertNil(old.handle)
        screen.frame(size, scale: 1, time: 1)
        XCTAssertTrue(screen.drawsRustPage)
        XCTAssertNotEqual(try XCTUnwrap(screen.hostedPage?.handle), handle)
        XCTAssertEqual(screen.runtime.root.selectedPage, 1)
    }

    func testASwipeThatTurnsThePageGoesOnOverAViewThatBlocksPaging() throws {
        try turnAcrossBlocker()
    }

    func testPagerOwnershipSurvivesInputAheadOfTheNextDisplayTimestamp() throws {
        try turnAcrossBlocker(lagged: true)
    }

    private func turnAcrossBlocker(lagged: Bool = false) throws {
        let size = CGSize(width: 200, height: 200)
        let screen = try Screen(document: LoomCompiler.compile("""
        state page = 0
        ZStack {
            Pager(selection: $page) { Rect(); Rect().frame(width: 200, height: 200).blocksPaging() }.frame(width: 200, height: 200)
        }
        """), title: "", size: size, state: [:])
        var uptime = 7.0
        if lagged { screen.clock.uptime = { uptime } }
        screen.frame(size, scale: 1, time: 0)
        for step in 1...6 {
            if step == 3 { uptime += 0.045 }
            screen.scroll(CGPoint(x: 180, y: 100), dx: -20, dy: 0, precise: true)
            screen.frame(size, scale: 1, time: Double(step) / 60)
        }
        screen.frame(size, scale: 1, time: 5)
        XCTAssertEqual(screen.runtime.value(of: "page"), .int(1))
        screen.scroll(CGPoint(x: 100, y: 100), dx: 120, dy: 0, precise: true)
        screen.frame(size, scale: 1, time: 10)
        XCTAssertEqual(screen.runtime.value(of: "page"), .int(1))
    }

    func testASwipeSettlesOnTheNearestPage() throws {
        let size = CGSize(width: 200, height: 200), point = CGPoint(x: 100, y: 100)
        let screen = try open("""
        state page = 0
        Pager(selection: $page) {
            Rect().onTap { emit("tap", 0) }
            Rect().onTap { emit("tap", 1) }
            Rect().onTap { emit("tap", 2) }
        }.frame(width: 200, height: 200)
            .onChange { emit("page", newValue) }
        """, size: size)
        screen.scroll(point, dx: -120, dy: 0, precise: true)
        screen.click(CGPoint(x: 150, y: 100))
        XCTAssertEqual(events, ["tap 1"])
        screen.frame(size, scale: 1, time: 5)
        XCTAssertEqual(events, ["tap 1", "page 1"])
    }

    private func open(_ source: String, _ state: [String: Value] = [:], rightToLeft: Bool = false) throws -> Screen {
        let screen = try make(source, state, rightToLeft: rightToLeft)
        time = 0
        screen.clock.uptime = { [unowned self] in self.time }
        _ = painted(screen, after: 0)
        return screen
    }

    private func painted(_ screen: Screen, after seconds: Double) -> [String: CGFloat] { places(screen, after: seconds).mapValues(\.minX) }

    private func places(_ screen: Screen, after seconds: Double, in size: CGSize? = nil) -> [String: CGRect] {
        var shown: [String: CGRect] = [:]
        time += seconds
        screen.frame(size ?? self.size, scale: 1, time: time)
        screen.hostedPage?.presentedArt()?.forEach { shown[$0.name] = $0.place.bounds(CGRect(origin: .zero, size: $0.size)) }
        return shown
    }

    private static let pages = """
    state page = 0
    on show(p) { page = p }
    Pager(selection: $page) { for i in range(4) { Media("\\(i)").fillWidth().fillHeight() } }.fillWidth().fillHeight().opacity(env.reduceMotion ? 1 : 0.5)
    """

    func testAReleasedPageSlidesToItsPlace() throws {
        let screen = try open(Self.pages), point = CGPoint(x: 100, y: 100)
        screen.scroll(point, dx: -120, dy: 0, precise: true)
        XCTAssertEqual(painted(screen, after: 0), ["0": -120, "1": 80])
        _ = screen.lift()
        XCTAssertEqual(painted(screen, after: 0)["1"], 80)
        let moving = try XCTUnwrap(painted(screen, after: 0.1)["1"])
        XCTAssertTrue((1...79).contains(moving), "\(moving)")
        XCTAssertEqual(painted(screen, after: 1), ["1": 0])
        screen.scroll(point, dx: -40, dy: 0, precise: true)
        time += 0.2
        _ = screen.lift()
        XCTAssertEqual(painted(screen, after: 0)["1"], -40)
        XCTAssertEqual(painted(screen, after: 1), ["1": 0])
    }

    func testDisablingAnActivePagerCancelsThePageChange() throws {
        let screen = try open("""
        state page = 0
        state locked = false
        Pager(selection: $page) {
            Rect().fillWidth().fillHeight()
            Rect().fillWidth().fillHeight()
        }.fillWidth().fillHeight().disabled(locked)
        """)
        screen.scroll(CGPoint(x: 100, y: 100), dx: -120, dy: 0, precise: true)
        XCTAssertTrue(screen.holdsPagerChain)
        screen.show(["locked": .bool(true)])
        _ = painted(screen, after: 0)
        _ = screen.lift()
        XCTAssertEqual(screen.runtime.value(of: "page"), .int(0))
    }

    func testSelectionChangedDuringASwipeKeepsTheNewPage() throws {
        let screen = try open(Self.pages)
        screen.scroll(CGPoint(x: 100, y: 100), dx: -120, dy: 0, precise: true)
        XCTAssertTrue(screen.holdsPagerChain)
        screen.show(["page": .int(1)])
        _ = painted(screen, after: 0)
        screen.scroll(CGPoint(x: 100, y: 100), dx: -120, dy: 0, precise: true)
        _ = screen.lift()
        XCTAssertEqual(screen.runtime.value(of: "page"), .int(1))
    }

    func testAStripOverThePagesKeepsTheirSwipes() throws {
        let document = try LoomCompiler.compile("""
        state blocks = true
        ZStack(alignment: .top) {
            Pager {
                Rect()
                Rect()
            }.frame(width: 200, height: 200)
            HStack { Rect().frame(width: 40, height: 30) }.frame(width: 200, height: 40).background(.white).blocksPaging(blocks)
        }
        """)
        let size = CGSize(width: 200, height: 200), strip = CGPoint(x: 100, y: 15), page = CGPoint(x: 100, y: 120)
        func offset(blocks: Bool, _ points: [CGPoint], pause: Double = 0) throws -> CGFloat {
            let screen = try Screen(document: document, title: "", size: size, state: ["blocks": .bool(blocks)])
            for (step, point) in points.enumerated() {
                screen.frame(size, scale: 1, time: Double(step) * (0.01 + pause))
                screen.scroll(point, dx: -30, dy: 0, precise: true)
            }
            return try XCTUnwrap(screen.hit(page) { $0.isPager }?.element).scrollOffset.x
        }
        XCTAssertEqual(try offset(blocks: true, [strip]), 0)
        XCTAssertEqual(try offset(blocks: false, [strip]), 30)
        XCTAssertEqual(try offset(blocks: true, [page]), 30)
        XCTAssertEqual(try offset(blocks: true, [page, strip]), 60)
    }

    func testHostRefusalDoesNotBeginEitherNestedTurn() throws {
        let screen = try open("""
        state inner = 0
        state outer = 1
        Pager(selection: $outer) {
            Rect()
            Pager(selection: $inner) { Rect(); Rect() }.fillWidth().fillHeight().onPage { emit("inner") }.id("inner")
            Rect()
        }.fillWidth().fillHeight().onPage { emit("outer") }.id("outer")
        """)
        let pagers = try ["inner", "outer"].map { try XCTUnwrap(screen.element(withId: $0)) }
        let wheel = { screen.scroll(CGPoint(x: 100, y: 100), dx: -230, dy: 0, precise: true) }
        screen.refusesWheel = { _, _ in true }
        XCTAssertEqual(seen { XCTAssertTrue(wheel()) }, [])
        XCTAssertEqual(pagers.map(\.scrollOffset.x), [0, 200])
        XCTAssertFalse(screen.holdsPagerChain)
        screen.refusesWheel = nil
        XCTAssertEqual(seen { XCTAssertTrue(wheel()) }, ["inner", "outer"])
        XCTAssertEqual(pagers.map(\.scrollOffset.x), [200, 230])
        XCTAssertTrue(screen.lift())
        XCTAssertEqual(["inner", "outer"].map { screen.runtime.value(of: $0) }, [.int(1), .int(2)])
    }

    func testAStripAtItsEndKeepsThePage() throws {
        func strip(_ width: Int) -> String {
            """
            VStack(spacing: 0) {
                ScrollView(.horizontal, wheel: "horizontal") { Rect().frame(width: \(width), height: 40) }.frame(width: 200, height: 40)
                Spacer()
            }.fillWidth().fillHeight()
            """
        }
        let pager = "Pager(selection: $inner) { Rect(); Rect() }.fillWidth().fillHeight()"
        let swipes: [(first: String, start: CGFloat, end: CGFloat, page: Int, offset: CGFloat)] = [
            (strip(260), 20, 20, 0, 60), (strip(260), 120, 120, 1, 0), (strip(260), 120, 20, 1, 0), (strip(200), 20, 20, 1, 0), (pager, 20, 20, 1, 200)
        ]
        for (index, swipe) in swipes.enumerated() {
            let screen = try open("""
            state page = 0
            state inner = 1
            Pager(selection: $page) { \(swipe.first); Rect() }.fillWidth().fillHeight()
            """)
            let strip = try XCTUnwrap(screen.hit(CGPoint(x: 100, y: 20)) { $0.kind == .hscroll }?.element)
            for step in 0..<10 {
                screen.scroll(CGPoint(x: 100, y: step == 0 ? swipe.start : swipe.end), dx: -20, dy: 0, precise: true)
                _ = painted(screen, after: 1.0 / 60)
            }
            _ = painted(screen, after: 5)
            XCTAssertEqual(screen.runtime.value(of: "page"), .int(swipe.page), "swipe \(index)")
            XCTAssertEqual(strip.scrollOffset.x, swipe.offset, "swipe \(index)")
        }
    }
}
