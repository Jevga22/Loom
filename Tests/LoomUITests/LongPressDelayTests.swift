import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class LongPressDelayTests: XCTestCase {
    var windows: [NSWindow] = []
    var scheduled: [(delay: TimeInterval, item: DispatchWorkItem)] = []
    var savedSchedule: ((TimeInterval, DispatchWorkItem) -> Void)?

    override func setUp() {
        savedSchedule = LoomView.scheduleLongPressWork
        LoomView.scheduleLongPressWork = { [unowned self] delay, item in self.scheduled.append((delay, item)) }
    }

    override func tearDown() {
        if let savedSchedule { LoomView.scheduleLongPressWork = savedSchedule }
        windows.forEach { $0.contentView = nil; $0.close() }
        windows = []
        scheduled = []
    }

    private func makeView(_ modifier: String = ".onLongPress(delay: 0.25) { holds += 1 }") throws -> LoomView {
        let doc = try Document(data: LoomCompiler.compile("""
        state holds = 0
        state taps = 0
        state drags = []
        state ends = 0
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 100, height: 100)
                .onTap { taps += 1 }
                \(modifier)
                .onDrag { if ended { ends += 1 } else { drags = drags + [dx] } }
                .id("tile")
        }
        """).encoded())
        let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 200))
        let window = NSWindow(contentRect: view.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        windows.append(window)
        view.updateNow()
        return view
    }

    private func event(_ view: LoomView, _ type: NSEvent.EventType, _ p: CGPoint) -> NSEvent {
        NSEvent.mouseEvent(with: type, location: view.convert(p, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: view.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
    }

    private func int(_ view: LoomView, _ name: String) -> Int { view.runtime.value(of: name)?.asInt ?? -1 }

    func testHoldUsesThePerViewDelayThenDragsOnEveryMoveAndNeverTaps() throws {
        let view = try makeView()
        view.mouseDown(with: event(view, .leftMouseDown, CGPoint(x: 50, y: 50)))
        XCTAssertEqual(scheduled.map(\.delay), [0.25])
        scheduled.first?.item.perform()
        XCTAssertEqual(int(view, "holds"), 1)
        view.mouseDragged(with: event(view, .leftMouseDragged, CGPoint(x: 51, y: 50)))
        XCTAssertEqual(view.runtime.value(of: "drags"), .list([.double(1)]))
        view.mouseUp(with: event(view, .leftMouseUp, CGPoint(x: 51, y: 50)))
        XCTAssertEqual(int(view, "ends"), 1)
        XCTAssertEqual(int(view, "taps"), 0)
        XCTAssertEqual(int(view, "holds"), 1)
    }

    func testReleaseRightAfterTheHoldEndsTheDragWithoutTapping() throws {
        let view = try makeView()
        view.mouseDown(with: event(view, .leftMouseDown, CGPoint(x: 50, y: 50)))
        scheduled.first?.item.perform()
        view.mouseUp(with: event(view, .leftMouseUp, CGPoint(x: 50, y: 50)))
        XCTAssertEqual(int(view, "ends"), 1)
        XCTAssertEqual(int(view, "taps"), 0)
    }

    func testAShortClickStillTaps() throws {
        let view = try makeView()
        view.mouseDown(with: event(view, .leftMouseDown, CGPoint(x: 50, y: 50)))
        view.mouseUp(with: event(view, .leftMouseUp, CGPoint(x: 50, y: 50)))
        scheduled.first?.item.perform()
        XCTAssertEqual(int(view, "taps"), 1)
        XCTAssertEqual(int(view, "holds"), 0)
        XCTAssertEqual(int(view, "ends"), 0)
    }

    func testWithoutADelayTheViewWideDelayAppliesAndTheDragKeepsItsThreshold() throws {
        let view = try makeView(".onLongPress { holds += 1 }")
        view.mouseDown(with: event(view, .leftMouseDown, CGPoint(x: 50, y: 50)))
        XCTAssertEqual(scheduled.map(\.delay), [LoomView.longPressDelay])
        scheduled.first?.item.perform()
        view.mouseDragged(with: event(view, .leftMouseDragged, CGPoint(x: 51, y: 50)))
        view.mouseUp(with: event(view, .leftMouseUp, CGPoint(x: 51, y: 50)))
        XCTAssertEqual(int(view, "holds"), 1)
        XCTAssertEqual(view.runtime.value(of: "drags"), .list([]))
        XCTAssertEqual(int(view, "ends"), 0)
        XCTAssertEqual(int(view, "taps"), 0)
    }

    func testTheLongPressDelayModifierMatchesTheArgument() throws {
        let view = try makeView(".onLongPress { holds += 1 }.longPressDelay(0.5)")
        view.mouseDown(with: event(view, .leftMouseDown, CGPoint(x: 50, y: 50)))
        XCTAssertEqual(scheduled.map(\.delay), [0.5])
        view.mouseUp(with: event(view, .leftMouseUp, CGPoint(x: 50, y: 50)))
    }

    func testAViewDisabledOrBusyDuringTheHoldRunsNoLongPress() throws {
        for state in ["disabled", "busy"] {
            let view = try makeView(".onLongPress(delay: 0.25) { holds += 1 }.\(state)(taps < 0)")
            view.mouseDown(with: event(view, .leftMouseDown, CGPoint(x: 50, y: 50)))
            view.runtime.set("taps", .int(-1))
            view.updateNow()
            scheduled.last?.item.perform()
            view.updateNow()
            XCTAssertEqual(int(view, "holds"), 0, state)
        }
    }
}
