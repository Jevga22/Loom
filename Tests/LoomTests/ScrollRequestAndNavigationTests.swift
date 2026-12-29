import Foundation
@testable import LoomCore
import XCTest

final class ScrollRequestAndNavigationTests: XCTestCase {
    func testStripWheelRulesAndFlightStep() {
        let strip = Element(node: 0, kind: .hscroll)
        (strip.frame, strip.contentSize, strip.storedStyle.stripWheel, strip.storedStyle.stripPassesWheel) = (CGRect(x: 0, y: 0, width: 100, height: 40), CGSize(width: 400, height: 40), true, true)
        XCTAssertEqual([strip.mapsVerticalWheel(dy: -2, precise: false), strip.takesStripWheel(dx: 0, dy: -2, precise: false), strip.mapsVerticalWheel(dy: -2, precise: true)], [true, true, false])
        strip.scrollOffset.x = 300
        XCTAssertEqual([strip.mapsVerticalWheel(dy: -2, precise: false), strip.takesStripWheel(dx: 0, dy: -2, precise: false)], [false, false])
        let flight = LoomScrollFlight(to: 200, shown: 0, endsAtBottom: false, parts: [(way: -200, curve: LoomScrollFlight.curve(horizontal: true), start: 0)])
        let mid = flight.step(for: strip, at: 0.1), instant = flight.step(for: strip, at: 0.1, reducesMotion: true)
        XCTAssertTrue(!mid.done && mid.offset > 0 && instant.done && instant.offset == 200)
    }
}
