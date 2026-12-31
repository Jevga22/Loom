import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class DocumentEventsTests: VisibleWindowTestCase {
    private var clock = 1000.0

    private let source = """
    state phases = []
    state inputs = []
    on liveScroll(phase, y, id, t) { phases = phases + [[phase, y, id, t > 0]] }
    on windowInput(kind, dx, dy, phase, precise, over, momentum) { inputs = inputs + [[kind, dy, phase, precise, over]] }
    ScrollView {
        VStack(spacing: 0) {
            for i in range(60) { Text("Row \\(i)").frame(height: 40).fillWidth() }
        }
    }.id("feed")
    """

    private func make(_ source: String, trust: LoomTrust = .app) throws -> (LoomView, NSWindow) {
        let window = makeWindow(frame: NSRect(x: 0, y: 0, width: 300, height: 400))
        let view = try loomView(source, width: 300, height: 400)
        view.runtime.trust = trust
        window.contentView = view
        view.updateNow()
        view.layerScrollMotion.now = { [unowned self] in self.clock }
        return (view, window)
    }

    private func list(_ view: LoomView, _ name: String) -> [[Value]] {
        (view.runtime.value(of: name)?.asList ?? []).map { $0.asList ?? [] }
    }

    func testProgrammaticScrollsDoNotRunLiveScroll() throws {
        let (view, _) = try make(source)
        view.scroll(try XCTUnwrap(view.firstScroll()), toOffset: 120, animated: false)
        XCTAssertTrue(list(view, "phases").isEmpty)
    }

    func testWindowInputMonitorFollowsTheHandlerAndTheWindow() throws {
        let (view, window) = try make(source)
        XCTAssertNotNil(view.windowInputMonitor)
        window.contentView = nil
        XCTAssertNil(view.windowInputMonitor)
        let (plain, _) = try make("Text(\"x\")")
        XCTAssertNil(plain.windowInputMonitor)
        let (untrusted, _) = try make(source, trust: .user)
        XCTAssertNil(untrusted.windowInputMonitor)
        untrusted.trust = .app
        XCTAssertNotNil(untrusted.windowInputMonitor)
    }

    func testWindowInputReportsScrollsOverTheViewWithoutConsumingThem() throws {
        let (view, window) = try make(source)
        let event = try XCTUnwrap(NSEvent.mouseEvent(with: .leftMouseDown, location: NSPoint(x: 50, y: 50), modifierFlags: [], timestamp: 0,
                                                     windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        view.reportWindowInput(event, in: window)
        let inputs = list(view, "inputs")
        XCTAssertEqual(inputs.count, 1)
        XCTAssertEqual(inputs.first?.first?.asString, "press")
        XCTAssertEqual(inputs.first?.last, .bool(true))
    }

    private func turnWheel(_ view: LoomView, _ lines: Int32, at p: CGPoint = CGPoint(x: 100, y: 100)) throws {
        view.scrollWheel(with: wheel(dy: lines, lines: true), at: p)
        view.layerScrollMotion.tick(0)
    }

    func testAMouseWheelRunsLiveScrollFromItsFirstStepUntilItRests() throws {
        let (view, _) = try make(source)
        var works: [DispatchWorkItem] = []
        view.layerScrollMotion.scheduleLiveEndWork = { _, work in works.append(work) }
        var observed: [Bool] = []
        view.addLiveScrollObserver { _, started in observed.append(started) }
        try turnWheel(view, 1)
        XCTAssertTrue(list(view, "phases").isEmpty, "a wheel turned at the top scrolls nothing")
        try turnWheel(view, -1)
        try turnWheel(view, -2)
        XCTAssertEqual(list(view, "phases").map { $0.first?.asString }, ["began", "changed", "changed"])
        XCTAssertEqual(list(view, "phases").map { $0[1].asDouble }, [0, 24, 72])
        works.filter { !$0.isCancelled }.forEach { $0.perform() }
        XCTAssertEqual(list(view, "phases").map { $0.first?.asString }, ["began", "changed", "changed", "ended"])
        XCTAssertTrue(observed.isEmpty, "hosts observe gestures only")
    }
}
