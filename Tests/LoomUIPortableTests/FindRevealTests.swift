import XCTest
@testable import LoomUI

final class FindRevealTests: XCTestCase {
    private let scroll = LoomRevealGeometry(viewport: 100, insetTop: 0, insetBottom: 20, contentHeight: 1000, scale: 2)

    private func line(_ y: CGFloat, x: CGFloat = 0) -> CGRect { CGRect(x: x, y: y, width: 40, height: 10) }

    func testAMatchOnSeveralLinesIsCenteredAsAWhole() throws {
        XCTAssertNil(FindReveal([]))
        var reveal = try XCTUnwrap(FindReveal([line(300), line(320)]))
        XCTAssertEqual(reveal.offset(in: scroll) { $0 }, scroll.centeredOffset(rowY: 300, rowHeight: 30))
        XCTAssertEqual(reveal.offset(in: scroll) { $0.offsetBy(dx: 0, dy: 200) }, scroll.centeredOffset(rowY: 500, rowHeight: 30))
    }

    func testAMatchTallerThanTheViewportShowsItsFirstLine() throws {
        var reveal = try XCTUnwrap(FindReveal([line(300), line(375)]))
        XCTAssertEqual(reveal.offset(in: scroll) { $0 }, scroll.centeredOffset(rowY: 300, rowHeight: 10))
        let tall = LoomRevealGeometry(viewport: 400, insetTop: 0, insetBottom: 0, contentHeight: 2000, scale: 2)
        XCTAssertEqual(reveal.offset(in: tall) { $0.offsetBy(dx: 0, dy: 600) }, tall.centeredOffset(rowY: 900, rowHeight: 10))
        var fits = try XCTUnwrap(FindReveal([line(300), line(370)]))
        XCTAssertEqual(fits.offset(in: scroll) { $0 }, scroll.centeredOffset(rowY: 300, rowHeight: 80))
    }

    func testShortContentDoesNotScroll() throws {
        var reveal = try XCTUnwrap(FindReveal([line(10)]))
        XCTAssertNil(reveal.offset(in: LoomRevealGeometry(viewport: 100, insetTop: 0, insetBottom: 0, contentHeight: 50, scale: 2)) { $0 })
    }

    func testAStripCentersTheFirstLineWithinItsContent() throws {
        let reveal = try XCTUnwrap(FindReveal([line(0, x: 200), line(20)]))
        XCTAssertEqual(reveal.distance(from: 50, viewport: 100, content: 500) { $0 }, 120)
        XCTAssertEqual(reveal.distance(from: 0, viewport: 100, content: 230) { $0 }, 130)
        XCTAssertEqual(reveal.distance(from: 30, viewport: 100, content: 500) { $0.offsetBy(dx: -200, dy: 0) }, -30)
        XCTAssertEqual(reveal.distance(from: 0, viewport: 100, content: 80) { $0 }, 0)
    }
}
