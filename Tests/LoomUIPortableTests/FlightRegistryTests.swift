import Foundation
import LoomCompiler
@testable import LoomCore
#if LOOM_PORTABLE
import LoomNavigation
@_spi(LoomDesktop) @testable import LoomUI
#else
@testable import LoomUI
#endif
import XCTest

final class FlightRegistryTests: XCTestCase {
    private final class Window: LoomHostWindow {
        let frame = CGRect.zero
        let windowNumber = 1
        let backingScaleFactor: CGFloat = 1
        let isKeyWindow = false
        let focusTarget: LoomFocusTarget? = nil
        func convertPoint(toScreen point: CGPoint) -> CGPoint { point }
        func convertPoint(fromScreen point: CGPoint) -> CGPoint { point }
        func makeKeyAndOrderFront(_ sender: Any?) {}
    }

    private final class Layer: LoomHostLayer {
        var frame = CGRect.zero
        var bounds = CGRect.zero
        var isHidden = false
        func removeFromSuperlayer() {}
    }

    private final class Landing: LoomFlightLandingEntry {
        let record: LoomFlightRecord
        init(_ record: LoomFlightRecord) { self.record = record }
    }

    private let window = Window()

    private func launch(_ id: String = "send", conceals: Layer? = nil) -> LoomFlightLaunch {
        LoomFlightLaunch(id: id, frame: CGRect(x: 0, y: 0, width: 10, height: 10), conceals: conceals)
    }

    private func rows(_ source: String) throws -> LoomRuntime {
        LoomRuntime(document: try LoomCompiler.compile(source), trust: .app)
    }

    private func find(_ id: String, in root: Element) -> Element? {
        root.style.id == id ? root : root.children.lazy.compactMap { self.find(id, in: $0) }.first
    }

    func testAFlightIsPendingThenLandingInItsOwnWindow() {
        var registry = LoomFlightRegistry<Landing>()
        let other = Window()
        let record = registry.launch(launch(), in: window, known: [])
        XCTAssertTrue(registry.isPending("send", in: window))
        XCTAssertFalse(registry.isPending("send", in: other) || registry.isPending("other", in: window) || registry.isLanding("send", in: window))
        XCTAssertFalse(registry.usesOverlay(of: window))
        record.parked = Layer()
        XCTAssertTrue(registry.usesOverlay(of: window))
        XCTAssertFalse(registry.usesOverlay(of: other))
        registry.take(record)
        XCTAssertTrue(registry.isEmpty)
        let landing = Landing(record)
        registry.add(landing)
        XCTAssertTrue(registry.isLanding("send", in: window) && registry.usesOverlay(of: window))
        XCTAssertFalse(registry.isPending("send", in: window) || registry.isLanding("send", in: other))
        XCTAssertTrue(registry.finish(landing))
        XCTAssertFalse(registry.finish(landing))
        XCTAssertTrue(registry.isEmpty)
        XCTAssertNotEqual(registry.launch(launch(), in: window, known: []).ghost, record.ghost)
    }

    func testAConcealedSourceShowsAfterItsLastFlight() {
        var registry = LoomFlightRegistry<Landing>()
        let source = Layer()
        let first = registry.launch(launch(conceals: source), in: window, known: [])
        let second = registry.launch(launch("copy", conceals: source), in: window, known: [])
        let plain = registry.launch(launch("plain"), in: window, known: [])
        registry.take(plain)
        XCTAssertNil(registry.revealed(by: plain))
        registry.take(second)
        XCTAssertNil(registry.revealed(by: second))
        registry.take(first)
        let landings = [Landing(first), Landing(first)]
        landings.forEach { registry.add($0) }
        XCTAssertTrue(registry.finish(landings[0]))
        XCTAssertNil(registry.revealed(by: first))
        XCTAssertTrue(registry.finish(landings[1]))
        XCTAssertTrue(registry.revealed(by: first) === source)
    }

    func testAGhostNameFindsTheSnapshotOfARunningFlight() throws {
        var registry = LoomFlightRegistry<Landing>()
        var launch = launch()
        #if canImport(CoreGraphics)
        launch.snapshot = CGContext(data: nil, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)?.makeImage()
        #else
        launch.snapshot = LoomPixelImage(width: 1, height: 1, bytesPerRow: 4, pixels: [0, 0, 0, 0])
        #endif
        let snapshot = try XCTUnwrap(launch.snapshot)
        let record = registry.launch(launch, in: window, known: [])
        XCTAssertTrue(registry.snapshot(named: record.ghost) === snapshot)
        XCTAssertNil(registry.snapshot(named: "loom.flight:99") ?? registry.snapshot(named: "loom.flight:") ?? registry.snapshot(named: String(record.serial)))
        registry.take(record)
        XCTAssertNil(registry.snapshot(named: record.ghost))
        registry.add(Landing(record))
        XCTAssertTrue(registry.snapshot(named: record.ghost) === snapshot)
    }

    func testAPictureOfTheHostCountsAsASnapshot() {
        final class Picture {}
        var registry = LoomFlightRegistry<Landing>()
        let picture = Picture(), record = registry.launch(launch(), picture: picture, in: window, known: [])
        XCTAssertTrue(record.hasSnapshot)
        XCTAssertTrue(registry.record(named: record.ghost)?.picture === picture)
        XCTAssertNil(registry.snapshot(named: record.ghost))
        let arrival = LoomFlightArrival(spots: [.init(element: Element(node: 0, kind: .rect, scope: .empty), frame: .zero)], source: .zero, snapshot: .zero, anchors: [:], since: 0)
        XCTAssertEqual(arrival.landing(at: 0, of: record)["ghost"], .string(record.ghost))
        XCTAssertFalse(registry.launch(launch(), in: window, known: []).hasSnapshot)
    }

    func testALaunchNeedsASizeAndWaitsAtLeastAMoment() {
        var launch = launch()
        XCTAssertTrue(launch.isVisible)
        XCTAssertEqual(launch.wait, 1)
        launch.timeout = 0
        launch.frame.size.height = 0
        XCTAssertFalse(launch.isVisible)
        XCTAssertEqual(launch.wait, 0.05)
    }

    func testAnArrivalMovesTheLaunchIntoTheDocument() {
        var registry = LoomFlightRegistry<Landing>()
        var launch = launch()
        launch.anchors = ["text": CGPoint(x: 1, y: 2)]
        launch.timeout = 2
        let spot = LoomFlightArrival.Spot(element: Element(node: 0, kind: .rect, scope: .empty), frame: CGRect(x: 0, y: 0, width: 5, height: 5))
        func arrival(_ record: LoomFlightRecord) -> LoomFlightArrival {
            LoomFlightArrival(of: record, at: [spot], since: 7, rect: { $0.offsetBy(dx: 10, dy: 20) }, point: { CGPoint(x: $0.x + 10, y: $0.y + 20) })
        }
        let plain = registry.launch(launch, in: window, known: []), first = arrival(plain)
        XCTAssertEqual([first.source, first.snapshot], [CGRect(x: 10, y: 20, width: 10, height: 10), CGRect(x: 10, y: 20, width: 10, height: 10)])
        XCTAssertEqual(first.anchors, ["text": CGPoint(x: 11, y: 22)])
        XCTAssertEqual(first.standInEnd(at: spot, of: plain), 9.5)
        launch.snapshotFrame = CGRect(x: -1, y: -1, width: 12, height: 12)
        XCTAssertEqual(arrival(registry.launch(launch, in: window, known: [])).snapshot, CGRect(x: 9, y: 19, width: 12, height: 12))
    }

    func testTheFrameInTheDocumentCountsScrollingAndSkipsTransparentParents() throws {
        let session = LoomLayoutSession(document: try LoomCompiler.compile("""
        ScrollView { VStack(spacing: 0) { Rect().frame(width: 50, height: 90) if true { Rect().frame(width: 50, height: 90).offset(x: 9).id("a") } } }.frame(width: 50, height: 60).margin(leading: 5, top: 7).id("scroll")
        """), measurer: ZeroTextMeasurer())
        let root = session.layout(in: CGSize(width: 100, height: 100))
        let a = try XCTUnwrap(find("a", in: root)), scroll = try XCTUnwrap(find("scroll", in: root))
        let top = a.layoutFrameInRoot
        scroll.scrollOffset.y = 30
        XCTAssertEqual(a.layoutFrameInRoot, top.offsetBy(dx: 0, dy: -30))
        XCTAssertEqual(top, CGRect(x: scroll.frame.minX, y: scroll.frame.minY + 90, width: 50, height: 90))
    }

    func testTargetOptionsAreClampedAndChecked() {
        func target(_ fields: [String: Value]) -> LoomFlightTarget { LoomFlightTarget(.record(LoomRecord(fields))) }
        XCTAssertEqual([LoomFlightTarget(.string("send")), target([:]), target(["hold": .double(.nan)])].map(\.hold), [0.5, 0.5, 0.5])
        XCTAssertEqual([target(["hold": .double(-1)]), target(["hold": .int(2)]), target(["hold": .double(9)])].map(\.hold), [0, 2, 5])
        XCTAssertFalse(LoomFlightTarget(.string("send")).standsIn || target(["standIn": .bool(false)]).standsIn)
        XCTAssertTrue(target(["standIn": .bool(true)]).standsIn)
        let frame = CGRect(x: 10, y: 20, width: 100, height: 50)
        XCTAssertEqual(target(["content": [5, -4, 30, 20]]).content(in: frame), CGRect(x: 15, y: 16, width: 30, height: 20))
        for sides: Value in [[5, 4, 30], [5, 4, 0, 20], [5, 4, 30, -1], [5, "a", 30, 20], .list([5, .double(.infinity), 30, 20]), "all"] {
            XCTAssertEqual(target(["content": sides]).content(in: frame), frame)
        }
    }

    func testADropFadesAndScalesOnlyWhenAsked() {
        XCTAssertEqual(LoomFlightDrop.fade.tracks, [.init(keyPath: "opacity", to: 0, curve: LoomCurve(kind: .timing("easeInOut"), duration: 0.15, delay: 0))])
        let shrink = LoomFlightDrop.shrink(to: 0.1, duration: 0.3, fadeDuration: 0.18), spring = LoomCurve.Kind.spring(mass: 3, stiffness: 1000, damping: 500, springDuration: 0.5)
        XCTAssertEqual(shrink.tracks, [.init(keyPath: "opacity", to: 0, curve: LoomCurve(kind: spring, duration: 0.18, delay: 0)),
                                       .init(keyPath: "transform.scale", to: 0.1, curve: LoomCurve(kind: spring, duration: 0.3, delay: 0))])
        XCTAssertEqual(shrink.span, 0.3)
        XCTAssertEqual(LoomFlightDrop(fadeDuration: 0.4).span, 0.4, "the snapshot stays until its fade is over")
        XCTAssertEqual(LoomFlightDrop.fade.look(at: 0.075).opacity, 0.5, accuracy: 1e-3)
        XCTAssertEqual(LoomFlightDrop.fade.look(at: 0.075).scale, 1)
        XCTAssertEqual(LoomFlightDrop.fade.look(at: 1).opacity, 0)
        XCTAssertEqual(shrink.look(at: 0).scale, 1)
        XCTAssertGreaterThan(shrink.look(at: 0.1).scale, shrink.look(at: 0.2).scale)
        XCTAssertEqual(shrink.look(at: 1).scale, 0.1, accuracy: 0.01)
        XCTAssertEqual(LoomFlightDrop(duration: 0, fadeDuration: -1).tracks.map(\.curve.duration), [0.01])
    }

    func testTheSourceIsTheRootOrTheFirstRenderedMatch() throws {
        let root = try XCTUnwrap(rows("""
        VStack {
            Rect().flightSource("send").id("hidden")
            Rect().flightSource("send").id("first")
            Rect().flightSource("send").id("second")
        }.flightSource("page")
        """).root)
        root.forEachDescendant { $0.rendered = $0.style.id != "hidden" }
        XCTAssertTrue(LoomFlightLaunch.source(of: "page", in: root) === root)
        XCTAssertEqual(LoomFlightLaunch.source(of: "send", in: root)?.style.id, "first")
        XCTAssertNil(LoomFlightLaunch.source(of: "none", in: root))
    }

    func testOnlyNewWholeTargetsCatchAFlight() throws {
        let runtime = try rows("""
        VStack {
            Rect().flightTarget("send").id("old")
            Rect().flightTarget("send").id("a")
            Rect().flightTarget("send").id("b")
            Rect().flightTarget("send").id("unrendered")
            Rect().flightTarget("other").id("other")
        }
        """)
        let root = try XCTUnwrap(runtime.root)
        root.forEachDescendant { e in
            e.renderObject = Layer()
            e.rendered = e.style.id != "unrendered"
        }
        XCTAssertEqual(LoomFlightWeakElement.targets(of: "send", in: root).count, 4)
        var registry = LoomFlightRegistry<Landing>()
        let record = registry.launch(launch(), in: window, known: [LoomFlightWeakElement(element: find("old", in: root))])
        var frames = ["a": CGRect(x: 0, y: 0, width: 50, height: 20), "b": CGRect(x: 0, y: 81, width: 50, height: 20)]
        func caught() -> [String] {
            LoomFlightArrival.spots(for: record, in: root, visible: CGRect(x: 0, y: 0, width: 50, height: 100)) { frames[$0.style.id] ?? .zero }.map { $0.element.style.id }
        }
        XCTAssertEqual(caught(), ["a", "b"])
        frames["b"]?.origin.y = 82
        XCTAssertEqual(caught(), [])
        frames["b"] = CGRect(x: 0, y: 30, width: 50, height: 0)
        XCTAssertEqual(caught(), [])
        find("b", in: root)?.renderObject = nil
        XCTAssertEqual(caught(), ["a"])
    }

    func testALandingDescribesTheFlightFromItsTarget() throws {
        let runtime = try rows("""
        VStack {
            VStack { Rect().flightTarget("send", content: [4, 5, 20, 10]).id("a") }.onFlight { }.id("row")
            Rect().flightTarget("send").id("b")
        }
        """)
        let root = try XCTUnwrap(runtime.root)
        let a = try XCTUnwrap(find("a", in: root)), b = try XCTUnwrap(find("b", in: root))
        XCTAssertTrue(a.flightHandler?.element === find("row", in: root))
        XCTAssertNil(b.flightHandler)
        var registry = LoomFlightRegistry<Landing>()
        var launch = launch()
        launch.cornerRadius = 6
        let record = registry.launch(launch, in: window, known: [])
        let arrival = LoomFlightArrival(spots: [.init(element: a, frame: CGRect(x: 100, y: 50, width: 40, height: 30)), .init(element: b, frame: CGRect(x: 100, y: 90, width: 40, height: 30))],
                                        source: CGRect(x: 10, y: 200, width: 60, height: 20), snapshot: CGRect(x: 8, y: 198, width: 64, height: 24), anchors: ["text": CGPoint(x: 20, y: 205)], since: 7)
        XCTAssertEqual(arrival.union, CGRect(x: 100, y: 55, width: 40, height: 65))
        func box(_ x: Double, _ y: Double, _ w: Double, _ h: Double) -> Value {
            .record(LoomRecord(["x": .double(x), "y": .double(y), "w": .double(w), "h": .double(h)]))
        }
        let landing = arrival.landing(at: 1, of: record)
        XCTAssertEqual(["x", "y", "w", "h", "since", "r", "tw", "th"].map { landing[$0]?.asDouble }, [-90, 110, 60, 20, 7, 6, 40, 30])
        XCTAssertEqual(landing["anchors"], .record(LoomRecord(["text": .record(LoomRecord(["x": .double(-80), "y": .double(115)]))])))
        XCTAssertEqual(landing["ghost"], .null)
        XCTAssertEqual(landing["snapshot"], box(-92, 108, 64, 24))
        XCTAssertEqual(landing["content"], box(0, 0, 40, 30))
        XCTAssertEqual(landing["union"], box(0, -35, 40, 65))
        XCTAssertEqual(landing["count"], .int(2))
        XCTAssertEqual(landing["index"], .int(1))
        XCTAssertEqual(landing["id"], .string("send"))
        XCTAssertEqual(arrival.landing(at: 0, of: record)["content"], box(4, 5, 20, 10))
        XCTAssertEqual(arrival.crop(CGRect(x: 90, y: 55, width: 30, height: 13)), CGRect(x: 0, y: 0, width: 0.5, height: 0.2))
        XCTAssertNil(arrival.crop(CGRect(x: 0, y: 55, width: 100, height: 13)))
        XCTAssertNil(LoomFlightArrival(spots: [], source: .zero, snapshot: .zero, anchors: [:], since: 0).crop(CGRect(x: 0, y: 0, width: 1, height: 1)))
    }

    func testAConcealedElementShowsAfterItsLastFlightAndTargetsMergeUniquely() throws {
        let root = try XCTUnwrap(rows("""
        VStack {
            Rect().flightSource("send").id("source")
            Rect().flightTarget("send").id("first")
            Rect().flightTarget("send").id("second")
        }
        """).root)
        let source = try XCTUnwrap(find("source", in: root))
        let first = try XCTUnwrap(find("first", in: root)), second = try XCTUnwrap(find("second", in: root))
        var registry = LoomFlightRegistry<Landing>()
        let a = registry.launch(launch("a"), in: window, known: [], concealedElement: source)
        let b = registry.launch(launch("b"), in: window, known: [], concealedElement: source)
        XCTAssertTrue(registry.holdsConcealed(source))
        registry.take(a)
        XCTAssertTrue(registry.holdsConcealed(source))
        XCTAssertNil(registry.revealedElement(by: a))
        registry.take(b)
        let landing = Landing(b)
        registry.add(landing)
        XCTAssertTrue(registry.holdsConcealed(source))
        XCTAssertNil(registry.revealedElement(by: b))
        XCTAssertTrue(registry.finish(landing))
        XCTAssertFalse(registry.holdsConcealed(source))
        XCTAssertTrue(registry.revealedElement(by: b) === source)
        let merged = LoomFlightWeakElement.merged([
            [LoomFlightWeakElement(element: first), LoomFlightWeakElement(element: second)],
            [LoomFlightWeakElement(element: first), LoomFlightWeakElement(element: nil)]
        ])
        XCTAssertEqual(merged.count, 2)
        XCTAssertTrue(merged[0].element === first && merged[1].element === second)
    }

    func testPrepareValidatesSourceVisibilityAndFrame() throws {
        let root = try XCTUnwrap(rows("""
        VStack {
            Rect().flightSource("send").id("hidden")
            Rect().flightSource("send").id("shown")
        }
        """).root)
        let shown = try XCTUnwrap(find("shown", in: root))
        root.forEachDescendant { $0.rendered = $0.style.id == "shown" }
        let prepared = LoomFlightLaunch.prepare(id: "send", in: root, localFrame: { _ in CGRect(x: 4, y: 6, width: 20, height: 10) })
        XCTAssertTrue(prepared?.source === shown)
        XCTAssertEqual(prepared?.frame, CGRect(x: 4, y: 6, width: 20, height: 10))
        XCTAssertNil(LoomFlightLaunch.prepare(id: "send", in: root, localFrame: { _ in CGRect(x: 4, y: 6, width: 0, height: 10) }))
        XCTAssertNil(LoomFlightLaunch.prepare(id: "missing", in: root, localFrame: { _ in CGRect(x: 4, y: 6, width: 20, height: 10) }))
    }

    #if LOOM_PORTABLE
    private final class Host: LoomFlightHost {
        var launched: [(launch: LoomFlightLaunch, known: [LoomFlightWeakElement], conceals: Element?)] = []
        var cancelled: [(id: String, animated: Bool)] = []
        var pending: Set<String> = []
        var landing: Set<String> = []

        func launch(_ launch: LoomFlightLaunch) -> Bool {
            self.launch(launch, known: [], concealsElement: nil)
        }

        func launch(_ launch: LoomFlightLaunch, known: [LoomFlightWeakElement], concealsElement: Element?) -> Bool {
            launched.append((launch, known, concealsElement))
            pending.insert(launch.id)
            return true
        }

        func cancel(_ id: String, animated: Bool) {
            cancelled.append((id, animated))
            pending.remove(id)
            landing.remove(id)
        }

        func isPending(_ id: String) -> Bool { pending.contains(id) }
        func isLanding(_ id: String) -> Bool { landing.contains(id) }
    }

    func testPortableLoomViewLaunchesFlightWithKnownTargetsReduceMotionAndNotifications() throws {
        let previousHost = LoomFlights.host
        let previousReduceMotion = LoomFlights.reduceMotion
        let previousOverride = LoomStandardLibrary.reduceMotionOverride
        defer {
            LoomFlights.host = previousHost
            LoomFlights.reduceMotion = previousReduceMotion
            LoomStandardLibrary.reduceMotionOverride = previousOverride
        }
        LoomStandardLibrary.reduceMotionOverride = false
        LoomFlights.reduceMotion = { false }
        let host = Host()
        LoomFlights.host = { _ in host }
        XCTAssertEqual(LoomFlights.ghostPrefix, LoomFlightRecord.ghostPrefix)
        let viewWindow = LoomViewWindow(size: CGSize(width: 400, height: 400))
        let context = LoomUIContext(theme: .light, localize: { $0 })
        let input = LoomView(document: try LoomCompiler.compile("""
        ZStack(alignment: .topLeading) {
            Rect().cornerRadius(12).frame(width: 200, height: 40).margin(leading: 20, top: 10).flightSource("send").id("field")
        }.frame(width: 400, height: 60)
        """), context: context, frame: CGRect(x: 10, y: 15, width: 400, height: 60), trust: .app)
        let list = LoomView(document: try LoomCompiler.compile("""
        VStack { Rect().frame(width: 100, height: 30).flightTarget("send").id("existing") }.frame(width: 400, height: 200)
        """), context: context, frame: CGRect(x: 0, y: 100, width: 400, height: 200), trust: .app)
        viewWindow.root.addSubview(input)
        viewWindow.root.addSubview(list)
        input.updateNow()
        list.updateNow()
        let source = try XCTUnwrap(input.element(id: "field"))
        let existing = try XCTUnwrap(list.element(id: "existing"))
        XCTAssertTrue(input.launchFlight("send", anchors: ["text": CGPoint(x: 5, y: 6)], conceals: true))
        let recorded = try XCTUnwrap(host.launched.last)
        XCTAssertEqual(recorded.launch.frame, CGRect(x: 30, y: 25, width: 200, height: 40))
        XCTAssertEqual(recorded.launch.cornerRadius, 12)
        XCTAssertEqual(recorded.launch.anchors, ["text": CGPoint(x: 15, y: 21)])
        XCTAssertTrue(recorded.conceals === source)
        XCTAssertEqual(recorded.known.count, 1)
        XCTAssertTrue(recorded.known.first?.element === existing)
        XCTAssertTrue(LoomFlights.isActive("send", in: viewWindow))
        LoomFlights.reduceMotion = { true }
        XCTAssertFalse(input.launchFlight("send"))
        XCTAssertFalse(LoomFlights.isActive("send", in: viewWindow))
        final class Counter: @unchecked Sendable { var value = 0 }
        let notified = Counter()
        let token = NotificationCenter.default.addObserver(forName: LoomFlights.didChangeNotification, object: nil, queue: nil) { _ in notified.value += 1 }
        defer { NotificationCenter.default.removeObserver(token) }
        LoomFlights.notifyChanged()
        XCTAssertEqual(notified.value, 1)
    }
    #endif
}
