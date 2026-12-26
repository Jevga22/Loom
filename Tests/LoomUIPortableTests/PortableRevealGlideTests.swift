#if LOOM_PORTABLE
import Foundation
import LoomCompiler
@testable import LoomCore
@testable import LoomNavigation
@_spi(LoomDesktop) @testable import LoomUI
import XCTest

final class PortableRevealGlideTests: XCTestCase {
    private final class Surface: LoomViewSurface {
        let session: LoomLayoutSession
        var inputCaptureHint: String?
        var lights: [LoomRevealLight] = []

        init(_ request: LoomViewSurfaceRequest) {
            session = LoomLayoutSession(document: request.document, state: request.state, measurer: ZeroTextMeasurer(), environment: request.environment,
                                        libraries: request.context.libraries, trust: request.trust, visibleRowsOnly: request.context.virtualizesLists)
        }

        func wear(_ theme: LoomTheme) {}
        func lightUp(_ light: LoomRevealLight) { lights.append(light) }
    }

    private static let source = """
    state items = []
    ScrollView {
        List(spacing: 0) {
            for item in items key item.id { Rect().frame(height: item.height).fillWidth().id("r\\(item.id)") }
        }
    }
    """

    private var time = 0.0
    private var hostNow: (() -> Double)!
    private var window: LoomViewWindow!
    private var view: LoomView!
    private var scroll: Element!
    private var surface: Surface!

    override func setUp() {
        super.setUp()
        LoomView.makeSurface = { Surface($0) }
        hostNow = LoomHostMotion.now
        LoomHostMotion.now = { [weak self] in self?.time ?? 0 }
    }

    override func tearDown() {
        LoomView.makeSurface = nil
        LoomHostMotion.now = hostNow
        LoomPortableInput.shared.reducesMotion = false
        (window, view, scroll, surface) = (nil, nil, nil, nil)
        super.tearDown()
    }

    private func items(_ ids: [Int], _ height: (Int) -> Double = { _ in 40 }) -> Value {
        .list(ids.map { .record(["id": .int($0), "height": .double(height($0))]) })
    }

    private func uneven(_ id: Int) -> Double { Double(30 + (abs(id) * 37) % 61) }

    private func show(_ source: String = PortableRevealGlideTests.source, _ ids: [Int] = Array(0..<400), height: (Int) -> Double = { _ in 40 }, theme: LoomTheme = .light) throws {
        time = 0
        window = LoomViewWindow(size: CGSize(width: 400, height: 300))
        view = LoomView(document: try LoomCompiler.compile(source), context: LoomUIContext(theme: theme, localize: { $0 }), initialState: ["items": items(ids, height)],
                        frame: CGRect(x: 0, y: 0, width: 400, height: 300), trust: .app)
        window.root.addSubview(view)
        view.updateNow()
        scroll = try XCTUnwrap(view.firstScroll())
        surface = try XCTUnwrap(view.surface as? Surface)
    }

    private func frame(at time: Double) {
        self.time = time
        view.advanceScrolling()
        view.updateNow()
    }

    private func change(_ ids: [Int], _ height: (Int) -> Double = { _ in 40 }) {
        view.runtime.set("items", items(ids, height))
        view.updateNow()
    }

    private func middle(_ id: String, line: UInt = #line) throws -> CGFloat {
        view.rect(of: try XCTUnwrap(view.element(id: id), id, line: line)).midY - view.rect(of: scroll).midY
    }

    private func turns() {
        for _ in 0..<4 {
            let turn = expectation(description: "turn")
            DispatchQueue.main.async { turn.fulfill() }
            wait(for: [turn], timeout: 20)
        }
    }

    func testARowNearbyIsReachedOnTheSpringOfTheMac() throws {
        try show()
        XCTAssertTrue(view.reveal(id: "r8"))
        XCTAssertEqual(try XCTUnwrap(view.scrollFlight(of: scroll)).remaining, 0.35)
        for (passed, share) in [(0, 0), (0.035, 0.23223), (0.07, 0.54478), (0.175, 0.94203), (0.35, 1)] {
            frame(at: passed)
            XCTAssertEqual(scroll.scrollOffset.y, 190 * share, accuracy: 0.01, "\(passed)")
        }
        XCTAssertEqual(scroll.scrollOffset.y, 190)
        XCTAssertNil(view.scrollFlight(of: scroll))
    }

    func testTheGlideStartsOnAPixelAfterAFractionalScroll() throws {
        try show()
        view.scroll(scroll, toOffset: 20.1, animated: false)
        XCTAssertTrue(view.reveal(id: "r8"))
        frame(at: 0.07)
        XCTAssertEqual(scroll.scrollOffset.y, 20 + 170 * 0.54478, accuracy: 0.01)
    }

    func testARowFarAwayIsReachedFromOneViewportAway() throws {
        try show()
        for (id, start, target) in [("r200", 7570, 7870), ("r20", 970, 670)] as [(String, CGFloat, CGFloat)] {
            let began = time
            XCTAssertTrue(view.reveal(id: id))
            XCTAssertEqual(scroll.scrollOffset.y, start)
            for (passed, share) in [(0.07, 0.39107), (0.175, 0.78112), (0.28, 0.97727), (0.315, 1.00154)] as [(Double, CGFloat)] {
                frame(at: began + passed)
                XCTAssertEqual(scroll.scrollOffset.y, start + (target - start) * share, accuracy: 0.05, "\(id) \(passed)")
            }
            frame(at: began + 0.36)
            XCTAssertEqual(scroll.scrollOffset.y, target)
            XCTAssertNil(view.scrollFlight(of: scroll))
        }
    }

    func testAGlideNobodyDrawsStillReachesItsRow() throws {
        try show()
        let later = LoomHostMotion.later
        var alarms: [(delay: Double, ring: () -> Void)] = []
        LoomHostMotion.later = { alarms.append(($0, $1)) }
        defer { LoomHostMotion.later = later }
        XCTAssertTrue(view.reveal(id: "r8"))
        let alarm = try XCTUnwrap(alarms.last)
        XCTAssertEqual(alarm.delay, LoomRevealMotion.duration + LoomScrollNavigationPlan.trailPadding, accuracy: 0.001)
        time = alarm.delay
        alarm.ring()
        XCTAssertEqual(scroll.scrollOffset.y, 190)
        XCTAssertNil(view.scrollFlight(of: scroll))
    }

    func testARevealJumpsWhereNoGlideIsSeenOrWanted() throws {
        for (name, prepare, animated) in [("reduced motion", { LoomPortableInput.shared.reducesMotion = true }, true), ("no window", { self.view.removeFromSuperview() }, true),
                                          ("hidden", { self.view.isHidden = true }, true), ("not animated", {}, false)] as [(String, () -> Void, Bool)] {
            LoomPortableInput.shared.reducesMotion = false
            try show()
            prepare()
            XCTAssertTrue(view.reveal(id: "r200", animated: animated))
            XCTAssertEqual(scroll.scrollOffset.y, 7870, name)
            XCTAssertNil(view.scrollFlight(of: scroll), name)
            XCTAssertEqual(surface.lights.map(\.start), [0], "\(name): the light does not wait")
            guard animated else { continue }
            view.revealMinimally(id: "r20", edge: .top, previous: nil)
            XCTAssertEqual(scroll.scrollOffset.y, 800, name)
            XCTAssertNil(view.scrollFlight(of: scroll), name)
        }
    }

    func testHoldingAnArrowKeyOnlyKeepsUnfinishedSteps() throws {
        try show()
        for step in 0..<20 {
            frame(at: Double(step) * 0.1)
            view.revealMinimally(id: "r\(8 + step)", edge: .bottom, previous: nil)
            XCTAssertLessThanOrEqual(try XCTUnwrap(view.scrolling.moves.first).parts.count, 4)
        }
        frame(at: 2.3)
        XCTAssertEqual(scroll.scrollOffset.y, 820)
        XCTAssertNil(view.scrollFlight(of: scroll))
    }

    func testAMinimalRevealGlidesToItsEdgeAndKeysAddUp() throws {
        try show()
        view.revealMinimally(id: "r8", edge: .bottom, previous: nil)
        XCTAssertEqual(scroll.scrollOffset.y, 0)
        frame(at: 0.07)
        XCTAssertEqual(scroll.scrollOffset.y, 60 * 0.54478, accuracy: 0.01)
        view.revealMinimally(id: "r9", edge: .bottom, previous: nil)
        XCTAssertEqual(scroll.scrollOffset.y, 60 * 0.54478, accuracy: 0.01)
        frame(at: 0.14)
        let left: CGFloat = 60 * 0.12072 + 40 * 0.45522
        XCTAssertEqual(scroll.scrollOffset.y, 100 - left, accuracy: 0.01)
        frame(at: 0.36)
        XCTAssertNotNil(view.scrollFlight(of: scroll))
        frame(at: 0.43)
        XCTAssertEqual(scroll.scrollOffset.y, 100)
        XCTAssertNil(view.scrollFlight(of: scroll))
        XCTAssertTrue(surface.lights.isEmpty)
    }

    func testTheEndOfTheGlideSaysWhatIsInSight() throws {
        try show()
        view.revealMinimally(id: "r9", edge: .bottom, previous: nil)
        frame(at: 0.07)
        view.revealMinimally(id: "r8", edge: .bottom, previous: nil)
        XCTAssertEqual(view.restingScrollOffset(of: scroll), 100)
        view.revealMinimally(id: "r1", edge: .top, previous: nil)
        XCTAssertEqual(scroll.scrollOffset.y, 100 * 0.54478, accuracy: 0.01)
        frame(at: 0.43)
        XCTAssertEqual(scroll.scrollOffset.y, 40)

        view.revealMinimally(id: "r9", edge: .bottom, previous: nil)
        view.revealMinimally(id: "r1", edge: .top, previous: nil)
        XCTAssertEqual(view.restingScrollOffset(of: scroll), 40)
    }

    func testARowJustAboveTheMiddleOfAPointKeepsItsGlide() throws {
        try show(height: { $0 == 0 ? 100.5.nextDown : 100 })
        view.scroll(scroll, toOffset: 300, animated: false)
        view.updateNow()
        XCTAssertTrue(view.reveal(id: "r1"))
        XCTAssertEqual(view.restingScrollOffset(of: scroll), 0)
        for step in 1...34 {
            frame(at: Double(step) * 0.01)
            let left = 1 - LoomRevealMotion.curve(near: true).progress(at: time)
            XCTAssertEqual(scroll.scrollOffset.y, 300 * CGFloat(left), accuracy: 0.001)
            XCTAssertTrue(view.reveal(id: "r1"))
            XCTAssertEqual(try XCTUnwrap(view.scrollFlight(of: scroll)).remaining, 0.35 - time, accuracy: 0.001)
        }
    }

    func testARowUnderTheTopInsetIsReachedAtOnceAsOnTheMac() throws {
        try show(Self.source.replacingOccurrences(of: "\n    }\n}", with: "\n    }\n}.contentInsets(top: 24, bottom: 16)"))
        view.scroll(scroll, toOffset: 100, animated: false)
        view.updateNow()
        view.revealMinimally(id: "r0", edge: .top, previous: "r1")
        XCTAssertEqual(scroll.scrollOffset.y, 0)
        XCTAssertNil(view.scrollFlight(of: scroll))
    }

    func testARowFarAwayGlidesOnItsCurveWhileItsListIsBuilt() throws {
        try show(height: uneven)
        let curve = LoomRevealMotion.curve(near: false)
        for (id, side) in [("r200", 1), ("r90", -1), ("r300", 1)] as [(String, CGFloat)] {
            XCTAssertNil(view.element(id: id))
            let began = time
            XCTAssertTrue(view.reveal(id: id))
            let row = try XCTUnwrap(view.element(id: id))
            for step in 0..<21 {
                let passed = Double(step) / 60
                frame(at: began + passed)
                XCTAssertTrue(view.element(id: id) === row)
                XCTAssertEqual(try middle(id), side * 300 * CGFloat(1 - curve.progress(at: passed)), accuracy: 0.6, "\(id) \(passed)")
            }
            frame(at: began + 0.36)
            XCTAssertEqual(try middle(id), 0, accuracy: 0.5)
            XCTAssertNil(view.scrollFlight(of: scroll))
        }
    }

    func testTheListStandsStillWhenAGlideUpThroughUnseenRowsStarts() throws {
        try show(height: uneven)
        view.scroll(scroll, toOffset: 9000, animated: false)
        view.updateNow()
        let top = view.rect(of: scroll).minY
        let first = try XCTUnwrap((0..<400).first { view.element(id: "r\($0)").map { view.rect(of: $0).maxY > top } == true })
        let shown = view.rect(of: try XCTUnwrap(view.element(id: "r\(first)")))
        XCTAssertTrue(view.reveal(id: "r\(first - 1)"))
        XCTAssertEqual(view.rect(of: try XCTUnwrap(view.element(id: "r\(first)"))).minY, shown.minY, accuracy: 0.01)
        XCTAssertNotNil(view.scrollFlight(of: scroll))
        let way = try middle("r\(first - 1)")
        frame(at: 0.07)
        XCTAssertEqual(try middle("r\(first - 1)"), way * (1 - 0.54478), accuracy: 0.6)
        frame(at: 0.36)
        XCTAssertEqual(try middle("r\(first - 1)"), 0, accuracy: 0.5)
    }

    func testRowsAddedAboveMoveNothingOnScreen() throws {
        for (height, target) in [(40, 310), (40.3, 311)] as [(Double, CGFloat)] {
            try show()
            XCTAssertTrue(view.reveal(id: "r8"))
            frame(at: 0.07)
            change([-3, -2, -1] + Array(0..<400), { $0 < 0 ? height : 40 })
            XCTAssertNotNil(view.scrollFlight(of: scroll))
            for passed in [0.07, 0.1, 0.14, 0.175, 0.34] {
                frame(at: passed)
                XCTAssertEqual(try middle("r8"), 190 * CGFloat(1 - LoomRevealMotion.curve(near: true).progress(at: passed)), accuracy: height == 40 ? 0.01 : 0.51, "\(height) \(passed)")
            }
            frame(at: 0.35)
            XCTAssertEqual(scroll.scrollOffset.y, target)
            XCTAssertNil(view.scrollFlight(of: scroll))
        }
    }

    func testARowThatComesToTheMiddleByItselfStaysThere() throws {
        let curve = LoomRevealMotion.curve(near: true)
        var (early, late) = (0.0, 0.35)
        for _ in 0..<60 {
            let time = (early + late) / 2
            if curve.progress(at: time) * 190 < 110 { early = time } else { late = time }
        }
        try show()
        XCTAssertTrue(view.reveal(id: "r8"))
        frame(at: early)
        change((0..<400).filter { $0 != 5 && $0 != 6 })
        XCTAssertEqual(try middle("r8"), 0, accuracy: 0.001)
        for passed in [early + 0.01, 0.2, 0.35] {
            frame(at: passed)
            XCTAssertEqual(scroll.scrollOffset.y, 110)
        }
        XCTAssertNil(view.scrollFlight(of: scroll))
        XCTAssertNotNil(surface.lights[0].opacity(at: 0.5))
    }

    func testARowThatMovesOnTheWayIsStillReachedInTime() throws {
        let rows = Array(0..<400)
        for (name, ids, height, target) in [("added", Array(0...5) + [500, 501] + Array(6..<400), { _ in 40 }, 270), ("removed", rows.filter { $0 != 5 && $0 != 6 }, { _ in 40 }, 110),
                                            ("grown", rows, { $0 == 5 ? 100 : 40 }, 250), ("moved", Array(0..<8) + Array(9..<15) + [8] + Array(15..<400), { _ in 40 }, 430)] as [(String, [Int], (Int) -> Double, CGFloat)] {
            for passed in [0, 0.07] {
                try show()
                XCTAssertTrue(view.reveal(id: "r8"))
                frame(at: passed)
                let shown = scroll.scrollOffset.y
                change(ids, height)
                frame(at: passed)
                let start = try middle("r8")
                XCTAssertEqual(scroll.scrollOffset.y, shown, accuracy: 0.01, name)
                var last = abs(start)
                for step in 1..<16 {
                    frame(at: passed + Double(step) / 60)
                    let left = try abs(middle("r8"))
                    XCTAssertLessThanOrEqual(left, last, "\(name) \(step)")
                    last = left
                }
                XCTAssertLessThan(last, abs(start))
                frame(at: 0.34)
                XCTAssertNotNil(view.scrollFlight(of: scroll), name)
                frame(at: 0.35)
                XCTAssertEqual(scroll.scrollOffset.y, target, "\(name) at \(passed)")
                XCTAssertNil(view.scrollFlight(of: scroll), name)
            }
        }
    }

    func testAGlideGoesOnWithoutItsRowAndEndsWithItsList() throws {
        try show()
        XCTAssertTrue(view.reveal(id: "r8"))
        frame(at: 0.07)
        change(Array(0..<8) + Array(9..<400))
        XCTAssertNil(surface.lights[0].place())
        frame(at: 0.35)
        XCTAssertEqual(scroll.scrollOffset.y, 190)
        XCTAssertTrue(view.reveal(id: "r200"))
        frame(at: 0.4)
        change(Array(0..<5))
        frame(at: 0.75)
        XCTAssertEqual(scroll.scrollOffset.y, 0)
        XCTAssertNil(view.scrollFlight(of: scroll))
    }

    func testARowThatGoesToAnotherListLeavesTheGlideAlone() throws {
        let list = Self.source.components(separatedBy: "\n").dropFirst().joined(separator: "\n") + ".frame(width: 200, height: 300)"
        try show("state items = []\nstate others = []\nHStack(spacing: 0) {\n\(list)\n\(list.replacingOccurrences(of: "in items", with: "in others"))\n}")
        XCTAssertTrue(view.reveal(id: "r8"))
        frame(at: 0.07)
        view.runtime.set("others", items([8]))
        change(Array(0..<8) + Array(9..<400))
        frame(at: 0.35)
        XCTAssertEqual(scroll.scrollOffset.y, 190)
        let place = try XCTUnwrap(surface.lights[0].place())
        XCTAssertFalse(place.host === scroll)
        XCTAssertEqual(place.frame, CGRect(x: 0, y: 0, width: 200, height: 40))
    }

    func testARowThatComesLaterIsReachedInAGlide() throws {
        try show(Self.source, Array(0..<5))
        view.revealWhenReady(id: "r8")
        turns()
        XCTAssertTrue(surface.lights.isEmpty)
        change(Array(0..<40))
        turns()
        XCTAssertEqual(surface.lights.map(\.start), [0])
        for (passed, share) in [(0, 0), (0.07, 0.54478), (0.35, 1)] as [(Double, CGFloat)] {
            frame(at: passed)
            XCTAssertEqual(scroll.scrollOffset.y, 190 * share, accuracy: 0.01)
        }
        view.revealMinimalWhenReady(id: "r250", edge: "bottom")
        turns()
        change(Array(0..<400))
        turns()
        XCTAssertEqual(scroll.scrollOffset.y, 9440)
        frame(at: 0.7)
        XCTAssertEqual(scroll.scrollOffset.y, 9740)
    }

    func testARowThatIsTakenApartOnTheWayIsBuiltAgainAndReached() throws {
        for (ids, target) in [(Array(0..<400), 15700), ([-3, -2, -1] + Array(0..<400), 15820)] as [([Int], CGFloat)] {
            try show("meta lazyMargin = 0\n" + Self.source)
            view.lazyKeep = 0
            view.lazyViewportPadding = 0
            XCTAssertTrue(view.reveal(id: "r399"))
            let row = try XCTUnwrap(view.element(id: "r399")), light = surface.lights[0]
            frame(at: 0.01)
            XCTAssertNil(view.element(id: "r399"))
            XCTAssertNil(light.place())
            change(ids)
            XCTAssertNil(view.element(id: "r399"))
            for step in 2..<35 { frame(at: Double(step) * 0.01) }
            XCTAssertNotNil(view.scrollFlight(of: scroll))
            frame(at: 0.36)
            XCTAssertEqual(scroll.scrollOffset.y, target)
            XCTAssertNil(view.scrollFlight(of: scroll))
            XCTAssertFalse(try XCTUnwrap(view.element(id: "r399")) === row)
            let place = try XCTUnwrap(light.place())
            XCTAssertTrue(place.host === scroll)
            XCTAssertEqual(place.frame, CGRect(x: 0, y: target + 260, width: 400, height: 40))
            XCTAssertNotNil(light.opacity(at: 0.5))
        }
    }

    func testAnotherScrollEndsTheGlideAndTheLightThatWaitsForIt() throws {
        for (id, stays) in [("r8", true), ("r200", false)] {
            for (name, act, offset) in [("wheel", { self.view.scrollByUser(self.scroll, by: 0) }, nil), ("jump", { self.view.scroll(self.scroll, toOffset: 500, animated: false) }, 500),
                                        ("offset", { self.scroll.scrollOffset.y = 600 }, 600), ("reveal", { _ = self.view.reveal(id: "r100", flash: false) }, 3870)] as [(String, () -> Void, CGFloat?)] {
                try show()
                XCTAssertTrue(view.reveal(id: id))
                frame(at: 0.07)
                let shown = scroll.scrollOffset.y, light = try XCTUnwrap(surface.lights.first)
                act()
                frame(at: 0.5)
                XCTAssertEqual(scroll.scrollOffset.y, offset ?? shown, "\(id) \(name)")
                XCTAssertEqual(light.opacity(at: 0.6) != nil, stays, "\(id) \(name)")
            }
        }
    }

    func testARevealOfTheSameRowKeepsTheGlideAndLightsAtOnce() throws {
        for (id, animated) in [("r8", true), ("r8", false), ("r200", true), ("r200", false)] {
            try show()
            XCTAssertTrue(view.reveal(id: id))
            frame(at: 0.07)
            let shown = scroll.scrollOffset.y
            XCTAssertTrue(view.reveal(id: id, animated: animated))
            XCTAssertEqual(scroll.scrollOffset.y, shown)
            XCTAssertEqual(surface.lights.map(\.start), [id == "r8" ? 0 : 0.35, 0.07])
            XCTAssertEqual(surface.lights[0].opacity(at: 0.1) == nil, id == "r200")
            frame(at: 0.35)
            XCTAssertEqual(try middle(id), 0)
            XCTAssertNil(view.scrollFlight(of: scroll))
        }
    }

    func testEveryFrameOfAMinimalGlideIsToldAsTheScrollOfTheReveal() throws {
        try show()
        var heard: [String] = []
        view.onScroll = { [weak view] _ in heard.append(view?.isPlacingMinimalReveal == true ? "reveal" : "scroll") }
        view.advanceScrolling()
        view.revealMinimalWhenReady(id: "r8", edge: "bottom") { heard.append("placed") }
        turns()
        XCTAssertEqual(heard, ["placed"])
        for passed in [0.1, 0.2, 0.35] { frame(at: passed) }
        XCTAssertEqual(heard, ["placed", "reveal", "reveal", "reveal"])
        view.scrollByUser(scroll, by: 40)
        view.advanceScrolling()
        XCTAssertTrue(view.reveal(id: "r9"))
        frame(at: 0.4)
        XCTAssertEqual(heard, ["placed", "reveal", "reveal", "reveal", "scroll", "scroll"])
    }

    func testTheLightLiesInTheCardOrTheListOfItsRow() throws {
        try show("""
        VStack(spacing: 0) {
            Rect().frame(height: 20).fillWidth().id("above")
            ScrollView {
                VStack(spacing: 0) {
                    Rect().frame(height: 500).fillWidth()
                    VStack(spacing: 0) {
                        Rect().frame(height: 30).fillWidth()
                        HStack(spacing: 0) { Rect().frame(width: 10, height: 40) }.id("inside")
                    }.frame(width: 300).cornerRadius(12).clip().id("card")
                    HStack(spacing: 0) { Rect().frame(width: 10, height: 40) }.id("plain")
                    Rect().frame(height: 500).fillWidth()
                }
            }.fillWidth().fillHeight()
        }
        """)
        let card = try XCTUnwrap(view.element(id: "card"))
        for (id, host, frame) in [("inside", card, CGRect(x: 0, y: 30, width: 300, height: 40)), ("plain", scroll, CGRect(x: 0, y: 570, width: 400, height: 40)),
                                  ("above", view.runtime.root, CGRect(x: 0, y: 0, width: 400, height: 20))] as [(String, Element, CGRect)] {
            surface.lights = []
            XCTAssertTrue(view.reveal(id: id))
            let light = try XCTUnwrap(surface.lights.first)
            for passed in [0, 0.1, 0.4] {
                self.frame(at: time + passed)
                let place = try XCTUnwrap(light.place())
                XCTAssertTrue(place.host === host, id)
                XCTAssertEqual(place.frame, frame, id)
            }
        }
        surface.lights = []
        XCTAssertTrue(view.reveal(id: "plain", flash: false))
        XCTAssertFalse(view.reveal(id: "missing"))
        XCTAssertTrue(surface.lights.isEmpty)
    }

    func testTheLightIsAPulseInTheColourOfTheFocus() throws {
        let accent = LoomTheme.rgb(0x2481cc), focus = LoomTheme.rgb(0xffcc00, 0.8)
        for (colors, color) in [(["accent": accent], accent.copy(alpha: 0.4)), (["accent": accent, "focus": focus], focus)] as [([String: LoomColor], LoomColor?)] {
            try show(theme: LoomTheme(colors: colors, isDark: false))
            XCTAssertTrue(view.reveal(id: "r8"))
            XCTAssertTrue(view.reveal(id: "r200"))
            XCTAssertEqual(surface.lights.map(\.color), [color, color])
            for (light, start) in zip(surface.lights, [0, 0.35]) {
                XCTAssertEqual(light.start, start)
                for (passed, opacity) in [(-0.3, 0), (0, 0), (0.05, 0.11612), (0.5, 0.5), (0.95, 0.11612)] {
                    XCTAssertEqual(try XCTUnwrap(light.opacity(at: start + passed)), opacity, accuracy: 0.0001, "\(passed)")
                }
                XCTAssertNil(light.opacity(at: start + 1))
            }
        }
    }
}
#endif
