import Foundation
import LoomCompiler
@testable import LoomCore
@testable import LoomUI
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
}
