@testable import LoomCore
import XCTest

final class ScrollerTests: XCTestCase {
    func testTheSizesOfTheBar() {
        XCTAssertEqual([LoomScroller.reach, LoomScroller.width, LoomScroller.hoverWidth, LoomScroller.inset], [12, 3, 7, 2])
    }

    func testTheBarStaysASecondAndThenFades() {
        XCTAssertEqual(LoomScroller.strength(after: 0), 1)
        XCTAssertEqual(LoomScroller.strength(after: 1), 1)
        XCTAssertEqual(LoomScroller.strength(after: 1.15), 0.5, accuracy: 0.001)
        XCTAssertEqual(LoomScroller.strength(after: 2), 0)
    }

    func testTrackHitZoneRespectsInsetsAndWideSkinnedKnob() throws {
        let style = LoomScrollIndicator.Style(width: 14, radius: 2, inset: 4, day: nil, night: nil, hoverWidth: 16)
        let track = try XCTUnwrap(LoomScrollTrack(width: 200, height: 200, contentHeight: 1000, scrollerInsets: (12, 16), chromeInsets: (0, 0), style: style))
        XCTAssertEqual([CGPoint(x: 195, y: 11), CGPoint(x: 195, y: 12), CGPoint(x: 195, y: 184), CGPoint(x: 180, y: 50), CGPoint(x: 179, y: 50)].map { track.contains($0) }, [false, true, false, true, false])
        XCTAssertEqual(track.rect(at: 0, expanded: false, scale: 2).minX, 182)
        XCTAssertEqual(track.offset(at: 184, grab: 1), 800, accuracy: 0.01)
    }
}
