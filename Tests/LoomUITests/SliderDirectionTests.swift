import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class SliderDirectionTests: StepSliderTestCase {
    private func view(_ source: String, rtl: Bool) throws -> LoomView {
        let view = try loomView(source, width: 400, height: 200, encoded: true)
        if rtl { view.userInterfaceLayoutDirection = .rightToLeft }
        return shown(view)
    }

    private func mouse(_ type: NSEvent.EventType, _ view: LoomView, _ e: Element, x: CGFloat) -> NSEvent {
        let r = view.rect(of: e)
        let p = view.convert(NSPoint(x: r.minX + x, y: r.midY), to: nil)
        return NSEvent.mouseEvent(with: type, location: p, modifierFlags: [], timestamp: 0, windowNumber: view.window!.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 1)!
    }

    private func click(_ view: LoomView, _ id: String, x: CGFloat) throws {
        let e = try XCTUnwrap(view.element(id: id))
        view.mouseDown(with: mouse(.leftMouseDown, view, e, x: x))
        view.mouseUp(with: mouse(.leftMouseUp, view, e, x: x))
        view.updateNow()
    }

    private func double(_ view: LoomView, _ name: String) -> Double { view.runtime.value(of: name)?.asDouble ?? .nan }

    private func sliders(_ extra: String) -> String {
        """
        state v = 50.0
        VStack(spacing: 10) {
            Slider(value: $v, min: 0, max: 100\(extra)).frame(width: 200, height: 20).id("s")
        }
        """
    }

    func testAPlainSliderFillsFromTheRightAndAClickMapsFromTheRight() throws {
        let view = try view(sliders(""), rtl: true)
        let e = try XCTUnwrap(view.element(id: "s"))
        XCTAssertTrue(e.style.flipsForRightToLeft)
        XCTAssertEqual((e.renderObject as? CALayer)?.transform.m11, -1)
        try click(view, "s", x: 50)
        XCTAssertEqual(double(view, "v"), 75, accuracy: 0.5)
    }

    func testASliderIsPressedDraggedAndHoveredWhileAFieldHasTheKeyboard() throws {
        let view = try view("""
        state v = 50.0
        state draft = ""
        state log = []
        VStack(spacing: 10) {
            TextField(text: $draft).frame(width: 200, height: 24).id("field")
            Slider(value: $v, min: 0, max: 100, lineWidth: 3).linear(["live": false]).onScrub { log.append(phase) }.frame(width: 200, height: 20).id("s")
        }
        """, rtl: false)
        view.focus(try XCTUnwrap(view.element(id: "field")))
        let e = try XCTUnwrap(view.element(id: "s"))
        view.mouseMoved(with: mouse(.mouseMoved, view, e, x: 40))
        view.updateNow()
        XCTAssertEqual(view.runtime.value(of: "log"), .list([.string("hover")]))
        view.mouseDown(with: mouse(.leftMouseDown, view, e, x: 50))
        view.mouseDragged(with: mouse(.leftMouseDragged, view, e, x: 150))
        XCTAssertEqual(double(view, "v"), 50)
        view.mouseUp(with: mouse(.leftMouseUp, view, e, x: 160))
        view.updateNow()
        XCTAssertEqual(double(view, "v"), 80, accuracy: 0.5)
    }
}

final class ControlPaddingTests: StepSliderTestCase {
    private func view(_ source: String, rtl: Bool = false) throws -> LoomView {
        let view = try loomView(source, width: 400, height: 500)
        if rtl { view.userInterfaceLayoutDirection = .rightToLeft }
        return shown(view)
    }

    func testPaddingInsetsWhatAControlDrawsInsteadOfStretchingIt() throws {
        let view = try view("""
        state on = true
        VStack(alignment: .center) {
            Toggle(isOn: $on).padding(10).id("toggle")
            ColorPicker(color: "#2481cc").padding(10).frame(width: 220).id("color")
        }
        """)
        let toggle = try XCTUnwrap(view.element(id: "toggle"))
        XCTAssertEqual(toggle.frame.size, CGSize(width: 64, height: 44))
        XCTAssertEqual((toggle.renderObject as? CALayer)?.bounds.size, CGSize(width: 44, height: 24))
        XCTAssertEqual((view.element(id: "color")?.renderObject as? CALayer)?.bounds.size, CGSize(width: 200, height: 122))
    }
}
