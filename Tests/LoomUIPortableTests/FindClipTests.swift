import XCTest
@testable import LoomUI

final class FindClipTests: XCTestCase {
    private let text = CGRect(x: 0, y: 0, width: 100, height: 20)

    private func layer(_ bounds: CGRect = CGRect(x: 0, y: 0, width: 60, height: 60), root: Bool = false, clips: Bool = true, scrolls: Bool = false) -> FindClipLayer {
        FindClipLayer(isRoot: root, clips: clips, scrolls: scrolls) { FindClipLayer.Placement(bounds: bounds) }
    }

    private var root: FindClipLayer { layer(CGRect(x: 0, y: 0, width: 80, height: 80), root: true) }

    func testEveryClippingLayerUpToTheRootCutsTheText() {
        XCTAssertEqual(FindClip.rect(text, through: [layer(), root], viewport: false), CGRect(x: 0, y: 0, width: 60, height: 20))
        XCTAssertEqual(FindClip.rect(text, through: [layer(clips: false), root], viewport: false), CGRect(x: 0, y: 0, width: 80, height: 20))
        XCTAssertEqual(FindClip.rect(text, through: [root, layer()], viewport: false), CGRect(x: 0, y: 0, width: 80, height: 20))
        XCTAssertNil(FindClip.rect(text, through: [layer()], viewport: false))
    }

    func testTextOutsideAScrollIsFoundButNotInTheViewport() {
        let scroll = layer(CGRect(x: 0, y: 0, width: 50, height: 10), scrolls: true)
        XCTAssertEqual(FindClip.rect(text, through: [scroll, root], viewport: false), text)
        XCTAssertEqual(FindClip.rect(text, through: [scroll, root], viewport: true), CGRect(x: 0, y: 0, width: 50, height: 10))
        XCTAssertEqual(FindClip.rect(text, through: [layer(), scroll, root], viewport: false), CGRect(x: 0, y: 0, width: 60, height: 20))
    }

    func testLayersThatChangeTheTextHideItFromTheSearch() {
        var masked = layer(clips: false)
        masked.isPlain = false
        XCTAssertNil(FindClip.rect(text, through: [masked, root], viewport: false))
        var rounded = layer()
        rounded.cornerRadius = 4
        XCTAssertNil(FindClip.rect(text, through: [rounded, root], viewport: false))
        rounded.clips = false
        XCTAssertNotNil(FindClip.rect(text, through: [rounded, root], viewport: false))
        let turned = FindClipLayer(clips: true) { FindClipLayer.Placement(x: CGPoint(x: 0.9, y: 0.1), bounds: self.text) }
        XCTAssertNil(FindClip.rect(text, through: [turned, root], viewport: false))
        let mirrored = FindClipLayer(clips: true) { FindClipLayer.Placement(zero: CGPoint(x: 100, y: 0), x: CGPoint(x: 99, y: 0), y: CGPoint(x: 100, y: 1), bounds: self.text) }
        XCTAssertEqual(FindClip.rect(text, through: [mirrored, root], viewport: false), CGRect(x: 0, y: 0, width: 80, height: 20))
    }

    func testOnlyClippingLayersAreMeasured() {
        let open = FindClipLayer { XCTFail("measured"); return FindClipLayer.Placement(bounds: .zero) }
        XCTAssertNotNil(FindClip.rect(text, through: [open, root], viewport: true))
    }

    func testGlyphsKeepTheirVisiblePart() {
        func glyph(_ width: CGFloat) -> LoomFindGlyph { LoomFindGlyph(range: NSRange(location: 3, length: 1), rect: CGRect(x: 0, y: 0, width: width, height: 10), line: 2) }
        let clip = CGRect(x: 0, y: 0, width: 20, height: 20)
        let cut = glyph(8).moved(by: CGPoint(x: 15, y: 4), visibleIn: clip)
        XCTAssertEqual(cut?.rect, CGRect(x: 15, y: 4, width: 5, height: 10))
        XCTAssertEqual(cut?.range, NSRange(location: 3, length: 1))
        XCTAssertEqual(cut?.line, 2)
        XCTAssertNil(glyph(8).moved(by: CGPoint(x: 20, y: 0), visibleIn: clip))
        XCTAssertEqual(glyph(0).moved(by: CGPoint(x: 5, y: 0), visibleIn: clip)?.rect, CGRect(x: 5, y: 0, width: 0, height: 10))
        XCTAssertNil(glyph(0).moved(by: CGPoint(x: 5, y: 16), visibleIn: clip))
    }
}
