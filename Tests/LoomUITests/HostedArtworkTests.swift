import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

private final class RecordingArtwork: LoomHostedArtwork {
    var sizes: [CGSize] = []
    var hosts = 0
    var playback: [Bool] = []

    override func arrange(_ element: Element, size: CGSize, scale: CGFloat, theme: LoomTheme) { sizes.append(size) }
    override func hostChanged() { hosts += 1 }
    override func playbackChanged() { playback.append(isPlayable) }
}

private final class PointerWindow: NSWindow {
    var pointer = NSPoint.zero
    override var mouseLocationOutsideOfEventStream: NSPoint { pointer }
}

final class HostedArtworkTests: XCTestCase {
    func testArtworkFollowsItsElementHostAndPlayback() throws {
        let artwork = RecordingArtwork()
        let doc = try Document(data: LoomCompiler.compile("state shown = true\nVStack(spacing: 0) { if shown { Media(\"art\").frame(width: 24, height: 16) } }").encoded())
        let view = LoomView(document: doc, frame: CGRect(x: 0, y: 0, width: 100, height: 60), layers: { _ in artwork })
        let window = NSWindow(contentRect: view.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        view.updateNow()
        XCTAssertEqual(artwork.sizes.last, CGSize(width: 24, height: 16))
        XCTAssertTrue(artwork.host === view && artwork.hosts == 1)
        XCTAssertNil(artwork.playbackVisibleAncestorID)
        XCTAssertTrue(artwork.playsMedia)

        artwork.setPlayable(true)
        XCTAssertTrue(artwork.isPlayable)
        XCTAssertEqual(artwork.playback.last, true)

        view.publish("shown", .bool(false))
        view.updateNow()
        XCTAssertNil(artwork.layer.superlayer)
        XCTAssertFalse(artwork.containsPointer())
    }

    func testArtworkKnowsWhetherThePointerIsOverIt() throws {
        let artwork = RecordingArtwork()
        let doc = try Document(data: LoomCompiler.compile("VStack(spacing: 0) { Media(\"art\").frame(width: 24, height: 16) }").encoded())
        let view = LoomView(document: doc, frame: CGRect(x: 0, y: 0, width: 100, height: 60), layers: { _ in artwork })
        let window = PointerWindow(contentRect: view.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        view.updateNow()
        let frame = artwork.layer.convert(artwork.layer.bounds, to: view.layer)
        window.pointer = view.convert(CGPoint(x: frame.midX, y: frame.midY), to: nil)
        XCTAssertTrue(artwork.containsPointer())
        let cover = NSView(frame: view.bounds)
        view.addSubview(cover)
        XCTAssertTrue(artwork.containsPointer(), "a view inside the host does not cover it")
        window.pointer = view.convert(CGPoint(x: frame.maxX + 5, y: frame.midY), to: nil)
        XCTAssertFalse(artwork.containsPointer())
        XCTAssertFalse(artwork.containsPointer(exposed: false))
    }

    func testControlFollowsAReplacedView() {
        let control = LoomHostedControl(NSView()), next = NSView(frame: CGRect(x: 0, y: 0, width: 12, height: 8))
        control.view = next
        XCTAssertTrue((control as LoomNativeControl).view === next)
    }

    func testControlKeepsItsViewAndDefaults() {
        let view = NSView(frame: .zero), control = LoomHostedControl(view)
        XCTAssertTrue(control.view === view)
        XCTAssertEqual(control.frame(for: CGRect(x: 1, y: 2, width: 3, height: 4)), CGRect(x: 1, y: 2, width: 3, height: 4))
        XCTAssertFalse(control.followsAncestorOpacity || control.followsAncestorMotion || control.followsAncestorTransforms)
    }

    func testControlCanKeepTheSizeOfItsView() {
        let control = LoomHostedControl(NSView(frame: CGRect(x: 0, y: 0, width: 30, height: 40)), keepsSize: true)
        XCTAssertEqual(control.frame(for: CGRect(x: 1, y: 2, width: 3, height: 4)), CGRect(x: 1, y: 2, width: 30, height: 40))
    }

    func testScrollViewReportsEveryOffsetChange() {
        let scroll = ScrollView(frame: CGRect(x: 0, y: 0, width: 100, height: 50))
        scroll.documentView = NSView(frame: CGRect(x: 0, y: 0, width: 100, height: 400))
        var offsets: [CGFloat] = []
        scroll.onScroll = { [weak scroll] in offsets.append(scroll?.offset.y ?? -1) }
        scroll.offset = CGPoint(x: 0, y: 120)
        XCTAssertEqual(scroll.offset.y, 120)
        XCTAssertEqual(offsets.last, 120)
        scroll.clips = false
        XCTAssertNotEqual(scroll.contentView.layer?.masksToBounds, true)
    }

    func testTextGhostFollowsItsCenterAndTint() throws {
        let image = try XCTUnwrap(LoomRaster.text(size: CGSize(width: 10, height: 6), scale: 2) {})
        XCTAssertEqual(CGSize(width: image.width, height: image.height), CGSize(width: 20, height: 12))
        let ghost = LoomTextGhost(image, frame: CGRect(x: 0, y: 0, width: 10, height: 6), scale: 2, tint: NSColor.red.cgColor)
        ghost.tintOpacity = 0.5
        XCTAssertEqual(ghost.tintOpacity, 0.5)
        ghost.center(in: CGRect(x: 0, y: 0, width: 30, height: 20), atLeast: CGSize(width: 40, height: 1))
        XCTAssertEqual(ghost.frame, CGRect(x: -5, y: 0, width: 40, height: 20))
        let host = NSView(frame: CGRect(x: 0, y: 0, width: 50, height: 50))
        host.wantsLayer = true
        ghost.attach(to: host)
        XCTAssertTrue(ghost.layer.superlayer === host.layer)
    }

    func testModalSourceKeepsTheCurrentOneForAForeignHost() {
        let view = NSView()
        LoomModalMorphContext.withSource(host: view) {
            XCTAssertTrue(LoomModalMorphContext.current?() === view)
            LoomModalMorphContext.withSource(host: nil) { XCTAssertTrue(LoomModalMorphContext.current?() === view) }
        }
    }
}
