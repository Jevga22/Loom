import AppKit
import LoomCore
import XCTest
@testable import LoomUI

private final class HostedBox: LoomHostProvider {
    let box = NSView(frame: NSRect(x: 0, y: 0, width: 20, height: 10))
    var nativeHost: LoomHost { box }
    func update(_ element: Element, theme: LoomTheme, animated: Bool) {}
}

private final class HostedDot: LoomLayerProvider {
    let dot = CALayer()
    weak var attachedHost: LoomHost?
    var nativeContent: LoomHostLayer { dot }
    func update(_ element: Element, size: CGSize, scale: CGFloat, space: CGColorSpace, theme: LoomTheme) {}
    func attached(to host: LoomHost?) { attachedHost = host }
}

private final class FocusController: LoomController {
    let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 80, height: 20))
    override func firstResponder() -> LoomFocusTarget? { field }
}

final class HostTypesTests: XCTestCase {
    func testPortableProvidersFillTheAppKitRequirements() {
        let box = HostedBox(), dot = HostedDot(), host = NSView()
        let control: LoomNativeControl = box, hosted: LoomHostedLayer = dot
        XCTAssertTrue(control.view === box.box)
        XCTAssertTrue(hosted.layer === dot.dot)
        hosted.hosted(in: host)
        XCTAssertTrue(dot.attachedHost === host)
        hosted.hosted(in: nil)
        XCTAssertNil(dot.attachedHost)
    }

    func testWindowTakesAPortableFocusTarget() {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 100, height: 40), styleMask: .borderless, backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        let controller = FocusController()
        window.contentView?.addSubview(controller.field)
        XCTAssertFalse(window.hasTextResponder)
        XCTAssertTrue(window.makeFirstResponder(controller.firstResponder()))
        XCTAssertTrue(window.hasTextResponder)
    }

    func testChangesOfAViewWithoutALayerCallTheirCompletion() {
        let view = NSView(frame: NSRect(x: 0, y: 0, width: 10, height: 10))
        var completed: [Bool] = []
        view._change(size: NSSize(width: 20, height: 30), animated: false) { completed.append($0) }
        view._change(size: NSSize(width: 40, height: 30), animated: true) { completed.append($0) }
        view._change(pos: NSPoint(x: 5, y: 6), animated: true) { completed.append($0) }
        XCTAssertNil(view.layer)
        XCTAssertEqual(completed, [true, true, true])
        XCTAssertEqual(view.frame.origin, NSPoint(x: 5, y: 6))
        XCTAssertEqual(view.frame.size, NSSize(width: 40, height: 30))
    }

    func testNamedTransitions() {
        XCTAssertFalse(ContainedViewLayoutTransition.named("linear", duration: nil).isAnimated)
        for (name, curve) in ["easeInOut": CAMediaTimingFunctionName.easeInEaseOut, "linear": .linear, "spring": .spring, "other": .easeOut] {
            XCTAssertEqual(ContainedViewLayoutTransition.named(name, duration: 0.3).timingFunction, curve)
            XCTAssertEqual(ContainedViewLayoutTransition.named(name, duration: 0.3).duration, 0.3)
        }
    }
}
