import AppKit
import XCTest
@testable import LoomUI

final class MagnifyTests: XCTestCase {
    private func make() -> (LoomMagnifyView, NSView, NSWindow) {
        let content = NSView(frame: .zero)
        let view = LoomMagnifyView(content, contentSize: NSSize(width: 160, height: 100))
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 240, height: 160), styleMask: [.borderless], backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        view.frame = NSRect(x: 0, y: 0, width: 240, height: 160)
        window.contentView?.addSubview(view)
        view.layoutSubtreeIfNeeded()
        return (view, content, window)
    }

    func testContentIsCentredAndMagnifiedAroundThePoint() {
        let (view, content, window) = make()
        defer { window.close() }
        XCTAssertEqual(content.frame, NSRect(x: 40, y: 30, width: 160, height: 100))
        view.add(magnify: 1, for: NSPoint(x: 60, y: 50))
        XCTAssertEqual(view.magnify, 2)
        XCTAssertEqual(content.frame.size, NSSize(width: 320, height: 200))
        XCTAssertEqual(content.frame.origin, NSPoint(x: 0, y: 0))
        view.add(magnify: 20, for: NSPoint(x: 100, y: 60))
        XCTAssertEqual(view.magnify, 8)
        view.resetMagnify()
        XCTAssertEqual(content.frame, NSRect(x: 40, y: 30, width: 160, height: 100))
    }

    func testScrollPansWithinTheEdges() throws {
        let (view, content, window) = make()
        defer { window.close() }
        view.add(magnify: 2, for: NSPoint(x: 120, y: 80))
        let start = content.frame.origin
        let cg = try XCTUnwrap(CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: 0, wheel2: 5000, wheel3: 0))
        view.scrollWheel(with: try XCTUnwrap(NSEvent(cgEvent: cg)))
        XCTAssertEqual(content.frame.origin.x, 0)
        XCTAssertEqual(content.frame.origin.y, start.y)
    }

    private func scrollEvent(_ delta: Int32, units: CGScrollEventUnit = .line, momentum: Int64 = 0, flags: CGEventFlags = .maskCommand) throws -> NSEvent {
        let cg = try XCTUnwrap(CGEvent(scrollWheelEvent2Source: nil, units: units, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0))
        cg.flags = flags
        cg.location = CGPoint(x: 60, y: (NSScreen.screens.first?.frame.height ?? 0) - 50)
        cg.setIntegerValueField(.scrollWheelEventMomentumPhase, value: momentum)
        return try XCTUnwrap(NSEvent(cgEvent: cg))
    }

    func testCommandScrollZoomsAroundThePointerAndSnapsBackToTheFittedSize() throws {
        let (view, content, window) = make()
        defer { window.close() }
        view.minMagnify = 0.25
        let fitted = content.frame

        view.scrollWheel(with: try scrollEvent(3, flags: []))
        XCTAssertEqual(view.magnify, 1)
        view.scrollWheel(with: try scrollEvent(30, units: .pixel, momentum: 2))
        XCTAssertEqual(view.magnify, 1)

        view.scrollWheel(with: try scrollEvent(1, units: .pixel))
        XCTAssertGreaterThan(view.magnify, 1)
        view.scrollWheel(with: try scrollEvent(6))
        let zoomed = content.frame
        XCTAssertGreaterThan(view.magnify, 2)
        view.scrollWheel(with: try scrollEvent(1))
        XCTAssertEqual((60 - content.frame.minX) / content.frame.width, (60 - zoomed.minX) / zoomed.width, accuracy: 0.01)
        XCTAssertEqual((50 - content.frame.minY) / content.frame.height, (50 - zoomed.minY) / zoomed.height, accuracy: 0.01)

        view.scrollWheel(with: try scrollEvent(-10))
        XCTAssertEqual(view.magnify, 1)
        XCTAssertEqual(content.frame, fitted)
        view.scrollWheel(with: try scrollEvent(100))
        XCTAssertEqual(view.magnify, 8)
        view.scrollWheel(with: try scrollEvent(-100))
        view.scrollWheel(with: try scrollEvent(-100))
        XCTAssertEqual(view.magnify, 0.25)
    }

    func testLayoutKeepsThePinchAnchorUntilTheViewportResizes() {
        let (view, content, window) = make()
        defer { window.close() }

        view.add(magnify: 1, for: NSPoint(x: 60, y: 50))
        let pinchedFrame = content.frame
        view.needsLayout = true
        view.layoutSubtreeIfNeeded()
        XCTAssertEqual(content.frame, pinchedFrame)

        view.setFrameSize(NSSize(width: 400, height: 240))
        view.updateLayout(size: view.bounds.size, animated: false)
        XCTAssertEqual(content.frame, NSRect(x: 40, y: 20, width: 320, height: 200))
    }

    func testPinchAtItsZoomLimitKeepsTheCurrentOrigin() {
        let (view, content, window) = make()
        defer { window.close() }

        view.maxMagnify = 2
        view.add(magnify: 1, for: NSPoint(x: 60, y: 50))
        let pinchedFrame = content.frame
        view.add(magnify: 0.5, for: NSPoint(x: 60, y: 50))
        view.add(magnify: 0, for: NSPoint(x: -1, y: 50))
        XCTAssertEqual(content.frame, pinchedFrame)
    }

    func testTheSameZoomIsReportedAgainAfterAReset() {
        let (view, _, window) = make()
        defer { window.close() }
        var reported: [CGFloat] = []
        view.onMagnify = { reported.append($0) }
        func zoomInAndWait() {
            view.zoomIn()
            let settled = expectation(description: "zoom reported")
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { settled.fulfill() }
            wait(for: [settled], timeout: 2)
        }
        zoomInAndWait()
        view.resetMagnify()
        zoomInAndWait()
        XCTAssertEqual(reported, [1.5, 1.5])
    }

    func testViewIsFreedWithPendingCallbacks() {
        weak var weakView: LoomMagnifyView?
        autoreleasepool {
            let (view, _, window) = make()
            view.onMagnify = { _ in }
            view.zoomIn()
            weakView = view
            view.removeFromSuperview()
            window.close()
        }
        XCTAssertNil(weakView)
    }
}
