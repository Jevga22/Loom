import Foundation
import XCTest
@testable import LoomUI

#if DEBUG
final class LiveRevisionsTests: XCTestCase {
    func testPublishDeduplicatesIdenticalCompiledBytesAndNotifies() {
        let revisions = LoomLiveRevisions()
        let fired = expectation(description: "notified")
        let sub = revisions.subscribe(id: "screen") { fired.fulfill() }
        defer { withExtendedLifetime(sub) {} }

        XCTAssertTrue(revisions.publish(id: "screen", compiled: Data([1, 2, 3])))
        XCTAssertFalse(revisions.publish(id: "screen", compiled: Data([1, 2, 3])))
        XCTAssertEqual(revisions.snapshot(for: "screen")?.revision, 1)
        XCTAssertEqual(revisions.snapshot(for: "screen")?.encodedByteCount, 3)
        XCTAssertEqual(revisions.observedIDs, ["screen"])
        XCTAssertEqual(revisions.snapshotIDs, ["screen"])
        wait(for: [fired], timeout: 2)
    }

    func testCancellingSubscriptionRemovesObservedID() {
        let revisions = LoomLiveRevisions()
        var sub: LoomLiveRevisions.Subscription? = revisions.subscribe(id: "temp") {}
        XCTAssertEqual(revisions.observedIDs, ["temp"])
        sub = nil
        XCTAssertTrue(revisions.observedIDs.isEmpty)
        XCTAssertNil(sub)
    }
}
#endif
