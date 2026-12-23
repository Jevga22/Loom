import LoomCore
import XCTest

final class ChartPreviewCursorTests: XCTestCase {
    private let area = CGRect(x: 10, y: 0, width: 200, height: 40)

    private func cursors(_ fractions: [CGFloat], paged: Bool = false) -> [String] {
        fractions.map { ChartPreviewInteraction.hit(at: area.minX + $0 * area.width, in: area, range: 0.2...0.6, paged: paged).cursor }
    }

    func testThePointerShowsWhatAPressWouldDo() {
        XCTAssertEqual(cursors([0.2, 0.4, 0.6, 0.95]), ["resizeLeftRight", "openHand", "resizeLeftRight", "pointingHand"])
    }

    func testAPagedPreviewHasNoHandles() {
        XCTAssertEqual(cursors([0.2, 0.4, 0.6, 0.95], paged: true), ["openHand", "openHand", "openHand", "pointingHand"])
    }
}
