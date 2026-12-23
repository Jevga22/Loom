import AppKit
import XCTest
@testable import LoomUI

final class NavigationHeaderTests: XCTestCase {
    func testShowingTheSameHeaderAgainUpdatesItsReservedHeight() {
        let navigation = LoomNavigationHost(LoomScreenHost(), nil)
        navigation.loadViewIfNeeded(NSRect(x: 0, y: 0, width: 800, height: 600))
        let header = NavigationBarStyle.surface()
        navigation.showHeader(.call, view: header, height: 0, realHeight: 40)
        XCTAssertEqual(navigation.barInset, 0)
        navigation.showHeader(.call, view: header, height: 40, realHeight: 40)
        XCTAssertEqual(navigation.barInset, 40)
    }
}
