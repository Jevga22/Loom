import AppKit
import LoomCompiler
import LoomCore
@testable import LoomUI
import XCTest

final class GlassPullTests: XCTestCase {
    private var reducesMotion = LoomControlTimeline.reducesMotion
    private var metal = LoomMetalGlass.enabled

    override func setUp() {
        super.setUp()
        (reducesMotion, metal) = (LoomControlTimeline.reducesMotion, LoomMetalGlass.enabled)
        LoomControlTimeline.reducesMotion = { false }
        LoomMetalGlass.enabled = false
    }

    override func tearDown() {
        LoomControlTimeline.reducesMotion = reducesMotion
        LoomMetalGlass.enabled = metal
        super.tearDown()
    }

    private func open(_ content: String) throws -> (LoomView, NSWindow) {
        let document = try LoomCompiler.compile("ZStack(alignment: .topLeading) {\n\(content)\n}.frame(width: 400, height: 300)")
        let view = LoomView(document: document, frame: NSRect(x: 0, y: 0, width: 400, height: 300))
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        view.updateNow()
        return (view, window)
    }

    private func button(_ id: String, _ size: CGSize, at origin: CGPoint) -> String {
        """
        ZStack { Rect().fill(.accent).frame(width: 20, height: 20).id("\(id)Icon") }.frame(width: \(size.width), height: \(size.height))
            .glass(radius: \(size.height / 2), interactive: true).onTap { }.offset(x: \(origin.x), y: \(origin.y)).id("\(id)")
        """
    }

    private func send(_ type: NSEvent.EventType, _ point: CGPoint, to view: LoomView) throws {
        let place = view.convert(NSPoint(x: point.x, y: view.isFlipped ? point.y : view.bounds.height - point.y), to: nil)
        let event = try XCTUnwrap(NSEvent.mouseEvent(with: type, location: place, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                                     windowNumber: view.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        switch type {
        case .leftMouseDown: view.mouseDown(with: event)
        case .leftMouseDragged: view.mouseDragged(with: event)
        default: view.mouseUp(with: event)
        }
    }

    private func layer(_ id: String, in view: LoomView) throws -> LoomLayer { try XCTUnwrap(view.element(id: id)?.renderObject as? LoomLayer, id) }

    func testAPulledGlassAndItsIconMoveInOneLayer() throws {
        for size in [CGSize(width: 36, height: 36), CGSize(width: 40, height: 40), CGSize(width: 200, height: 40)] {
            let (view, window) = try open(button("glass", size, at: CGPoint(x: 100, y: 120)))
            defer { window.close() }
            let start = CGPoint(x: 106, y: 140), glass = try layer("glass", in: view), icon = try XCTUnwrap(view.element(id: "glassIcon")?.appKitLayer)
            XCTAssertTrue(sequence(first: icon, next: \.superlayer).contains { $0 === glass })
            try send(.leftMouseDown, start, to: view)
            let lift = try XCTUnwrap(glass.animation(forKey: LoomGlassTouch.key) as? CASpringAnimation)
            XCTAssertEqual([lift.mass, lift.stiffness, lift.damping], [1.36, 568, 39.7])
            for pull in [10.0, 30, 60, 120] {
                for (x, y) in [(pull, 0), (0, pull), (pull, pull), (-pull, 0)] {
                    try send(.leftMouseDragged, CGPoint(x: start.x + x, y: start.y + y), to: view)
                    let shown = glass.transform, rule = LoomGlassTouchPlan.stretch(size: size, tracking: true, delta: CGPoint(x: x, y: y))
                    XCTAssertEqual(Double(shown.m11), rule.scaleX, accuracy: 1e-6)
                    XCTAssertEqual(Double(shown.m22), rule.scaleY, accuracy: 1e-6)
                    XCTAssertEqual(Double(try XCTUnwrap(glass.pressTransform).m41), rule.tx, accuracy: 1e-6)
                    XCTAssertEqual(Double(try XCTUnwrap(glass.pressTransform).m42), rule.ty, accuracy: 1e-6)
                    XCTAssertNil(glass.animation(forKey: LoomGlassTouch.key))
                }
            }
            try send(.leftMouseUp, start, to: view)
            let release = try XCTUnwrap(glass.animation(forKey: LoomGlassTouch.key) as? CASpringAnimation)
            XCTAssertEqual([release.mass, release.stiffness, release.damping], [2, 460, 21.8])
        }
    }

    func testOnlyThePressedBlockOfAGroupMoves() throws {
        let blocks = ["title", "call", "strip"], size = CGSize(width: 60, height: 40)
        let content = blocks.enumerated().map { button($1, size, at: CGPoint(x: 20 + 80 * $0, y: 20)) }.joined(separator: "\n")
        for (index, pressed) in blocks.enumerated() {
            let (view, window) = try open("ZStack(alignment: .topLeading) {\n\(content)\n}.frame(width: 400, height: 300).glassGroup(spacing: 5)")
            defer { window.close() }
            let start = CGPoint(x: 50 + 80 * index, y: 40)
            try send(.leftMouseDown, start, to: view)
            try send(.leftMouseDragged, CGPoint(x: start.x + 20, y: start.y), to: view)
            XCTAssertEqual(try blocks.filter { try layer($0, in: view).pressTransform != nil }, [pressed])
        }
    }

    func testReducedMotionKeepsTheGlassStill() throws {
        LoomControlTimeline.reducesMotion = { true }
        let (view, window) = try open(button("glass", CGSize(width: 40, height: 40), at: CGPoint(x: 100, y: 120)))
        defer { window.close() }
        let glass = try layer("glass", in: view), resting = glass.transform
        try send(.leftMouseDown, CGPoint(x: 120, y: 140), to: view)
        try send(.leftMouseDragged, CGPoint(x: 150, y: 140), to: view)
        XCTAssertTrue(CATransform3DEqualToTransform(glass.transform, resting))
        XCTAssertNil(glass.pressTransform)
        try send(.leftMouseUp, CGPoint(x: 150, y: 140), to: view)
        XCTAssertTrue(view.pressGlass(id: "glass", transform: CATransform3DMakeScale(1.1, 1.1, 1), motion: .immediate))
        XCTAssertTrue(CATransform3DEqualToTransform(glass.transform, resting))
    }

    func testTheLightOfAPressCoversOnlyThePressedLooks() throws {
        var pressed = MetalGlassLook()
        let resting = pressed
        pressed.interacting = true
        XCTAssertNil(MetalGlassLook.shared([]))
        XCTAssertNil(MetalGlassLook.shared([resting, resting])?.lit)
        XCTAssertNil(MetalGlassLook.shared([pressed, pressed])?.lit)
        XCTAssertEqual(MetalGlassLook.shared([resting, pressed, resting])?.lit, [1])
        XCTAssertEqual(MetalGlassLook.shared([resting, pressed, resting])?.look.interacting, true)
        XCTAssertEqual(MetalGlassLook.shared([resting, resting])?.look.interacting, false)
    }
}
