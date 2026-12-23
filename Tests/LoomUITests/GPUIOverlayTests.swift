#if DEBUG && os(macOS)
import AppKit
import LoomCompiler
import LoomCoreAnimation
import XCTest
@testable import LoomUI

final class GPUIOverlayTests: XCTestCase {
    func testUnsupportedGradientIsVisible() {
        let overlay = LoomGPUIOverlay()
        let bounds = CGRect(x: 0, y: 0, width: 60, height: 60)
        let model = LoomStrokeLayer(bounds: bounds, stroke: .init(rect: bounds.insetBy(dx: 2, dy: 2), width: 4), end: 1)
        let paint = LoomLinearGradient(start: .zero, end: .init(x: 0, y: 1), colors: Array(repeating: NSColor.red.cgColor, count: 3))
        overlay.apply(model, paint: paint, scale: 2, rotation: .init(.rotation, .tween(0, 1), duration: 1), trim: nil, animated: false, view: nil)
        XCTAssertEqual(overlay.frame, bounds)
        XCTAssertEqual(overlay.borderColor, NSColor.magenta.cgColor)
        XCTAssertEqual(overlay.borderWidth, 2)
        XCTAssertNil(overlay.drawing)
    }

    func testBackendSelectionAndReuse() throws {
        let ring = StoryRingLayer()
        ring.bounds = CGRect(x: 0, y: 0, width: 120, height: 120)
        var model = LoomStoryRingModel()
        model.upload = 0.25
        let saved = LoomFrameCommit.transaction
        defer { LoomFrameCommit.transaction = saved }
        LoomFrameCommit.transaction = .init(targetTime: 1)
        ring.apply(model)
        let layer = try XCTUnwrap(ring.sublayers?.last)
        if LoomGPUIOverlay.enabled {
            let overlay = try XCTUnwrap(layer as? LoomGPUIOverlay)
            XCTAssertNil(overlay.mask)
            func pixels() throws -> Data { try XCTUnwrap(overlay.drawing?.picture?.dataProvider?.data) as Data }
            let count = { (data: Data) in stride(from: 3, to: data.count, by: 4).filter { data[$0] > 127 }.count }
            let first = try XCTUnwrap(overlay.drawing), arc = try pixels()
            XCTAssertEqual(first.ring.arcs.count, 1)
            XCTAssertEqual(first.ring.arcs[0].length, .pi / 2, accuracy: 0.001)
            XCTAssertTrue((150...220).contains(count(arc)))
            LoomFrameCommit.transaction = .init(targetTime: 1.5)
            ring.apply(model)
            let rotated = try pixels()
            XCTAssertNotEqual(arc, rotated)
            XCTAssertEqual(count(arc), count(rotated), accuracy: 5)
            model.upload = nil
            model.loading = true
            model.active = true
            ring.apply(model)
            XCTAssertEqual(overlay.drawing?.ring.arcs.count, 30)
            XCTAssertTrue((680...800).contains(count(try pixels())))
            LoomFrameCommit.transaction = .init(targetTime: 2.75)
            ring.apply(model)
            XCTAssertTrue((100...620).contains(count(try pixels())))
            XCTAssertTrue(overlay === ring.sublayers?.last)
        } else {
            XCTAssertTrue(layer is CAGradientLayer)
            XCTAssertTrue(layer.mask is CAShapeLayer)
        }
        ring.reset()
        XCTAssertNil(layer.superlayer)
    }

    func testLoadingRingsFollowTheFrameClock() throws {
        try XCTSkipUnless(LoomGPUIOverlay.enabled, "Requires the GPUI backend")
        let view = LoomView(document: try LoomCompiler.compile("Text(\"Stories\")"), trust: .app)
        let clock = LoomFrameClock(view: view)
        view.frameClock = clock
        clock.drive(period: 1.0 / 60, from: 1)
        var model = LoomStoryRingModel()
        model.loading = true
        let rings = [60, 48].map { side -> StoryRingLayer in
            let ring = StoryRingLayer()
            ring.gpuiView = view
            ring.bounds = CGRect(x: 0, y: 0, width: side, height: side)
            ring.apply(model)
            return ring
        }
        defer { rings.forEach { $0.reset() } }
        let overlays = try rings.map { try XCTUnwrap($0.sublayers?.last as? LoomGPUIOverlay) }
        let before = try overlays.map { try XCTUnwrap($0.drawing?.ring) }
        clock.advanceManual(to: 1.5)
        let after = try overlays.map { try XCTUnwrap($0.drawing?.ring) }
        for (old, new) in zip(before, after) { XCTAssertNotEqual(old, new) }
        XCTAssertEqual(after[0].arcs, after[1].arcs)
    }

    func testARingIsOneItemScaledWithItsLayer() throws {
        try XCTSkipUnless(LoomGPUIOverlay.enabled, "Requires the GPUI backend")
        let root = LoomGPUIPlainLayer(), ring = StoryRingLayer()
        root.isGeometryFlipped = true
        root.bounds = CGRect(x: 0, y: 0, width: 200, height: 200)
        root.addSublayer(ring)
        ring.bounds = CGRect(x: 0, y: 0, width: 60, height: 60)
        ring.position = CGPoint(x: 100, y: 100)
        ring.transform = CATransform3DMakeScale(0.5, 0.5, 1)
        var model = LoomStoryRingModel()
        model.loading = true
        ring.apply(model)
        let overlay = try XCTUnwrap(ring.sublayers?.last as? LoomGPUIOverlay)
        overlay.opacity = 1
        let source = try XCTUnwrap(overlay.drawing?.ring)
        let mirror = GPUIMirror()
        _ = mirror.frame(root: root, size: root.bounds.size, scale: 2, time: 1)
        let drawn = mirror.items.compactMap { item -> GPUIRing? in
            if case .ring(let ring) = item { return ring }
            return nil
        }
        XCTAssertEqual(drawn.count, 1)
        XCTAssertEqual(drawn.first?.rect, CGRect(x: 85, y: 85, width: 30, height: 30))
        XCTAssertEqual(drawn.first?.radius, source.radius / 2)
        XCTAssertEqual(drawn.first?.width, source.width / 2)
        XCTAssertEqual(drawn.first?.arcs, source.arcs)
    }

    func testALoadingRingStaysVisibleInAWindowWithoutASurface() throws {
        try checkFallback { view in LoomGPUIHost.returnToPictures(view) }
    }

    func testALoadingRingStaysVisibleWithoutARenderer() throws {
        let before = (LoomGPUIRenderer.shared, LoomGPUIHost.enabled)
        LoomGPUIRenderer.shared = nil
        LoomGPUIHost.enabled = true
        defer { (LoomGPUIRenderer.shared, LoomGPUIHost.enabled) = before }
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 60, height: 60), styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        try checkFallback { view in
            window.contentView = view
            LoomGPUIHost.attach(window)
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
    }

    private func checkFallback(_ fallBack: (LoomView) -> Void) throws {
        let before = (LoomGPUIOverlay.enabled, GPUIText.enabled, GPUIFlatScene.enabled)
        LoomGPUIOverlay.enabled = true
        defer { (LoomGPUIOverlay.enabled, GPUIText.enabled, GPUIFlatScene.enabled) = before }
        let view = LoomView(document: try LoomCompiler.compile("StoryRing(loading: true).frame(width: 60, height: 60)"), frame: CGRect(x: 0, y: 0, width: 60, height: 60), trust: .app)
        view.updateNow()
        func ring(_ layer: CALayer?) -> StoryRingLayer? { layer as? StoryRingLayer ?? layer?.sublayers?.lazy.compactMap(ring).first }
        let layer = try XCTUnwrap(ring(view.layer))
        XCTAssertTrue(layer.sublayers?.last is LoomGPUIOverlay)
        fallBack(view)
        view.updateNow()
        XCTAssertEqual(layer.sublayers?.count, 2)
        let shown = try XCTUnwrap(layer.sublayers?.last as? CAGradientLayer)
        XCTAssertEqual(shown.opacity, 1)
        XCTAssertEqual(shown.frame, layer.bounds)
        XCTAssertTrue(shown.mask is CAShapeLayer || shown.mask is CAReplicatorLayer)
        let image = try XCTUnwrap(LoomRaster.image(in: layer.bounds, scale: 1, space: LoomRasterSpace.sRGB) { shown.render(in: $0) })
        let pixels = try XCTUnwrap(image.dataProvider?.data) as Data
        XCTAssertGreaterThan(stride(from: 3, to: pixels.count, by: 4).filter { pixels[$0] > 127 }.count, 50)
    }
}
#endif
