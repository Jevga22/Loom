import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@_spi(LoomTools) @testable import LoomUI

final class MediaGridZoomTests: XCTestCase {
    private var windows: [NSWindow] = []

    override func tearDown() {
        windows.forEach { $0.close() }
        windows = []
        super.tearDown()
    }

    private func items(_ count: Int, video: Bool = false) -> Value {
        .list((0..<count).map { .record(["id": .int($0), "video": .bool(video && $0 % 2 == 0)]) })
    }

    private func make(_ source: String, count: Int = 24, width: CGFloat = 360, height: CGFloat = 360, video: Bool = false) throws -> LoomView {
        let doc = try LoomCompiler.compile(source)
        let view = LoomView(document: try Document(data: doc.encoded()), frame: NSRect(x: 0, y: 0, width: width, height: height))
        let window = NSWindow(contentRect: view.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        windows.append(window)
        window.orderFrontRegardless()
        view.runtime.set("items", items(count, video: video))
        view.updateNow()
        CATransaction.flush()
        return view
    }

    private let zoom = """
    state items = []
    state clipPhoto = false
    state columns = 3
    ScrollView {
        LazyGrid(columns: columns, spacing: 2) {
            for it in items key it.id {
                ZStack {
                    Rect().fill("#3366cc").fillWidth().fillHeight().clip(clipPhoto).id("photo\\(it.id)")
                    Rect().fill("#ffffff").frame(width: 18, height: 10).margin(4)
                }.frame(width: "100%").aspect(1).cornerRadius(columns < 4 ? 8 : 2).clip().animation(.snappy).id("c\\(it.id)")
            }
        }
    }
    """

    private let plain = """
    state items = []
    state columns = 3
    ScrollView {
        LazyGrid(columns: columns, spacing: 2) {
            for it in items key it.id {
                Rect().fill("#3366cc").frame(width: "100%").aspect(1).animation(.snappy).id("c\\(it.id)")
            }
        }
    }
    """

    private let fading = """
    state items = []
    state columns = 3
    state fade = 1
    ScrollView {
        LazyGrid(columns: columns, spacing: 2) {
            for it in items key it.id {
                ZStack {
                    Rect().fill("#3366cc").fillWidth().fillHeight().opacity(fade).animation(duration: 0.25).id("f\\(it.id)")
                }.frame(width: "100%").aspect(1).clip().animation(.snappy).id("c\\(it.id)")
            }
        }
    }
    """

    private func layer(_ view: LoomView, _ id: String) throws -> LoomLayer {
        try XCTUnwrap(view.element(id: id)?.renderObject as? LoomLayer)
    }

    private func geometryKeys(_ layer: CALayer) -> [String] {
        (layer.animationKeys() ?? []).filter { $0 == "position" || $0 == "bounds" || $0 == "bounds.size" }
    }

    private func descendants(_ layer: CALayer) -> [CALayer] {
        var out: [CALayer] = []
        func visit(_ node: CALayer) {
            for child in node.sublayers ?? [] {
                out.append(child)
                visit(child)
            }
        }
        visit(layer)
        return out
    }

    func testUniformGridZoomUsesOneTransformAndLeavesFillSublayersStill() throws {
        let view = try make(zoom)
        let tile = try layer(view, "c0")
        let start = tile.frame
        view.runtime.set("columns", .int(6), animation: 0.3)
        view.updateNow()
        XCTAssertNotNil(tile.animation(forKey: "transform"))
        XCTAssertNil(tile.animation(forKey: "bounds"))
        XCTAssertNil(tile.animation(forKey: "position"))
        XCTAssertEqual(tile.bounds.size.width, try XCTUnwrap(view.element(id: "c0")?.frame.width), accuracy: 0.6)
        XCTAssertNotEqual(tile.frame.size.width, start.width)
        for child in descendants(tile) {
            XCTAssertTrue(geometryKeys(child).isEmpty, "\(child) \(geometryKeys(child))")
        }
        let fill = try XCTUnwrap(descendants(tile).first { abs($0.bounds.width - tile.bounds.width) < 0.6 && abs($0.bounds.height - tile.bounds.height) < 0.6 })
        XCTAssertNil(fill.animation(forKey: "transform"))
    }

    func testFillSharesTheSnappedTileEdgesAtBothScales() throws {
        for scale: CGFloat in [1, 2] {
            let view = try make(zoom)
            view.setDeveloperRasterScale(scale)
            CATransaction.flush()
            let tile = try layer(view, "c1")
            let fill = try layer(view, "photo1")
            XCTAssertEqual(fill.frame, tile.bounds)
            view.runtime.set("columns", .int(6), animation: 0.3)
            view.updateNow()
            XCTAssertEqual(tile.bounds.width, scale == 1 ? 59 : 58)
            XCTAssertEqual(fill.frame, tile.bounds)
            XCTAssertNotNil(tile.animation(forKey: "transform"))
            XCTAssertNil(fill.animation(forKey: "transform"))
            XCTAssertTrue(geometryKeys(fill).isEmpty)
        }
    }

    func testZoomKeepsStartAndEndGeometryAndClipping() throws {
        let view = try make(zoom)
        let tile = try layer(view, "c1")
        let start = tile.presentation()?.frame ?? tile.frame
        let startRadius = tile.cornerRadius
        view.runtime.set("columns", .int(6), animation: 0.3)
        view.updateNow()
        let shown = tile.presentation() ?? tile
        XCTAssertEqual(shown.frame.minX, start.minX, accuracy: 1.0)
        XCTAssertEqual(shown.frame.minY, start.minY, accuracy: 1.0)
        XCTAssertEqual(shown.frame.width, start.width, accuracy: 1.0)
        XCTAssertEqual(shown.frame.height, start.height, accuracy: 1.0)
        XCTAssertTrue(tile.masksToBounds)
        XCTAssertEqual(startRadius, 8, accuracy: 0.1)
        XCTAssertEqual(tile.cornerRadius, 2, accuracy: 0.1)
        let end = try XCTUnwrap(view.element(id: "c1")?.frame)
        XCTAssertEqual(tile.bounds.size, view.renderer.snap(end).size)
    }

    func testInterruptedZoomRetargetsFromThePresentedFrame() throws {
        let view = try make(zoom)
        let tile = try layer(view, "c2")
        view.runtime.set("columns", .int(6), animation: 0.3)
        view.updateNow()
        CATransaction.flush()
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
        let mid = tile.presentation()?.frame ?? tile.frame
        view.runtime.set("columns", .int(4), animation: 0.3)
        view.updateNow()
        let shown = tile.presentation() ?? tile
        XCTAssertEqual(shown.frame.minX, mid.minX, accuracy: 1.5)
        XCTAssertEqual(shown.frame.minY, mid.minY, accuracy: 1.5)
        XCTAssertEqual(shown.frame.width, mid.width, accuracy: 1.5)
        XCTAssertNotNil(tile.animation(forKey: "transform"))
        XCTAssertEqual(tile.bounds.width, try XCTUnwrap(view.element(id: "c2")?.frame.width), accuracy: 0.6)
    }

    func testBadgeKeepsItsOwnStartSizeWhileTheTileZooms() throws {
        let view = try make(zoom)
        let tile = try layer(view, "c0")
        let badge = try XCTUnwrap(descendants(tile).first { abs($0.bounds.width - 18) < 0.6 && abs($0.bounds.height - 10) < 0.6 })
        let start = badge.presentation()?.frame ?? badge.frame
        view.runtime.set("columns", .int(6), animation: 0.3)
        view.updateNow()
        XCTAssertEqual(badge.bounds.width, 18, accuracy: 0.1)
        XCTAssertEqual(badge.bounds.height, 10, accuracy: 0.1)
        let shown = badge.presentation() ?? badge
        let visual = badge.convert(shown.bounds, to: view.layer)
        XCTAssertEqual(visual.width, start.width, accuracy: 1.5)
        XCTAssertEqual(visual.height, start.height, accuracy: 1.5)
        XCTAssertNotNil(badge.animation(forKey: "transform"))
    }

    func testNonUniformResizeKeepsBoundsAnimation() throws {
        let view = try make("""
        state tall = false
        VStack { Rect().fill("#3366cc").frame(width: 80, height: tall ? 80 : 40).animation(.snappy).id("card") }
        """, count: 0, width: 120, height: 120)
        let card = try layer(view, "card")
        view.runtime.set("tall", .bool(true), animation: 0.3)
        view.updateNow()
        XCTAssertNotNil(card.animation(forKey: "bounds"))
        XCTAssertNil(card.animation(forKey: "transform"))
    }

    func testPlainGridCellWithoutSublayersKeepsBoundsAnimation() throws {
        let view = try make(plain)
        let cell = try layer(view, "c0")
        view.runtime.set("columns", .int(6), animation: 0.3)
        view.updateNow()
        XCTAssertNotNil(cell.animation(forKey: "bounds"))
        XCTAssertNil(cell.animation(forKey: "transform"))
    }

    func testIndependentOpacityAnimationStillRunsOnAZoomingTile() throws {
        let view = try make(fading)
        view.runtime.set("columns", .int(6), animation: 0.3)
        view.runtime.set("fade", .double(0.2), animation: 0.25)
        view.updateNow()
        let fade = try layer(view, "f0")
        XCTAssertNotNil(fade.animation(forKey: "opacity"))
        XCTAssertTrue(geometryKeys(fade).isEmpty)
    }

    func testTilesEnteringTheViewportDuringZoomDoNotFlipFromNowhere() throws {
        let view = try make(zoom, count: 80, height: 180)
        let scroll = try XCTUnwrap(view.firstScroll())
        view.scroll(scroll, by: 240)
        view.updateNow()
        view.runtime.set("columns", .int(6), animation: 0.3)
        view.updateNow()
        view.scroll(scroll, by: 180)
        view.updateNow()
        let late = try layer(view, "c40")
        XCTAssertNil(late.animation(forKey: "transform"))
        let end = try XCTUnwrap(view.element(id: "c40")?.frame)
        XCTAssertEqual(late.bounds.size, view.renderer.snap(end).size)
    }

    func testOffscreenTilesDoNotAnimateAZoom() throws {
        let view = try make(zoom, count: 60, height: 160)
        let scroll = try XCTUnwrap(view.firstScroll())
        view.scroll(scroll, by: 400)
        view.updateNow()
        CATransaction.flush()
        guard let hidden = view.element(id: "c0")?.renderObject as? LoomLayer else { return }
        view.runtime.set("columns", .int(6), animation: 0.3)
        view.updateNow()
        if hidden.superlayer != nil, hidden.frame.maxY < scroll.scrollOffset.y - 20 {
            XCTAssertNil(hidden.animation(forKey: "transform"))
            XCTAssertNil(hidden.animation(forKey: "bounds"))
        }
    }

    func testSettledZoomClearsTheTransformAndMatchesLayout() throws {
        let view = try make(zoom)
        view.runtime.set("columns", .int(6), animation: 0.05)
        view.updateNow()
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.2))
        view.updateNow()
        let tile = try layer(view, "c0")
        XCTAssertTrue(CATransform3DIsIdentity(tile.transform) || tile.animation(forKey: "transform") != nil)
        XCTAssertEqual(tile.frame.width, try XCTUnwrap(view.element(id: "c0")?.frame.width), accuracy: 0.6)
        XCTAssertTrue(tile.masksToBounds)
        XCTAssertEqual(tile.cornerRadius, 2, accuracy: 0.1)
    }

    func testDescendantStyleTransformSurvivesAZoom() throws {
        let view = try make("""
        state items = []
        state columns = 3
        ScrollView {
            LazyGrid(columns: columns, spacing: 2) {
                for it in items key it.id {
                    ZStack {
                        Rect().fill("#3366cc").fillWidth().fillHeight()
                        Rect().fill("#ffffff").frame(width: 18, height: 10).scale(0.8).rotation(12).id("b\\(it.id)")
                    }.frame(width: "100%").aspect(1).clip().animation(.snappy).id("c\\(it.id)")
                }
            }
        }
        """)
        let badge = try layer(view, "b0")
        let before = badge.transform
        XCTAssertFalse(CATransform3DIsIdentity(before))
        view.runtime.set("columns", .int(6), animation: 0.3)
        view.updateNow()
        XCTAssertTrue(CATransform3DEqualToTransform(badge.transform, before))
        XCTAssertNil(badge.animation(forKey: "bounds"))
        XCTAssertNil(badge.animation(forKey: "position"))
    }

    func testMaskedPhotoClipFollowsTheTileAtTheEndOfZoom() throws {
        let view = try make(zoom)
        view.runtime.set("clipPhoto", .bool(true))
        view.updateNow()
        CATransaction.flush()
        let tile = try layer(view, "c3")
        let photo = try layer(view, "photo3")
        XCTAssertTrue(photo.masksToBounds)
        view.runtime.set("columns", .int(5), animation: 0.3)
        view.updateNow()
        XCTAssertTrue(tile.masksToBounds)
        XCTAssertTrue(descendants(tile).contains { $0 === photo })
        XCTAssertTrue(photo.masksToBounds)
        XCTAssertEqual(photo.bounds.size, tile.bounds.size)
        XCTAssertTrue(geometryKeys(photo).isEmpty)
    }
}
