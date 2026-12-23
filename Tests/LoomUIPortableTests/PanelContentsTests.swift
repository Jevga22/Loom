import Foundation
import XCTest
@testable import LoomUI

final class PanelContentsTests: XCTestCase {
    func testWatchCoalescesNotificationsAndUnwatchStopsThem() {
        var count = 0
        let observer = NotificationCenter.default.addObserver(forName: LoomPanelContents.changed, object: nil, queue: .main) { _ in
            count += 1
        }
        defer { NotificationCenter.default.removeObserver(observer) }

        LoomPanelContents.contentsChanged()
        let none = expectation(description: "none")
        DispatchQueue.main.async { none.fulfill() }
        wait(for: [none], timeout: 2)
        XCTAssertEqual(count, 0)

        LoomPanelContents.watch()
        LoomPanelContents.contentsChanged()
        LoomPanelContents.contentsChanged()
        let one = expectation(description: "coalesced")
        DispatchQueue.main.async { one.fulfill() }
        wait(for: [one], timeout: 2)
        XCTAssertEqual(count, 1)

        LoomPanelContents.unwatch()
        LoomPanelContents.unwatch()
        LoomPanelContents.contentsChanged()
        let stopped = expectation(description: "stopped")
        DispatchQueue.main.async { stopped.fulfill() }
        wait(for: [stopped], timeout: 2)
        XCTAssertEqual(count, 1)
    }
}
