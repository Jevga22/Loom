import Foundation
@testable import LoomUI
import XCTest

final class ImageWorkTests: XCTestCase {
    private var turns: [() -> Void] = []
    private var commits = 0

    private func makeDeliveries() -> LoomImageDeliveries {
        LoomImageDeliveries(schedule: { self.turns.append($0) }, commit: { self.commits += 1; $0() })
    }

    private func turn() {
        let batch = turns
        turns.removeAll()
        for action in batch { action() }
    }

    func testDeliveriesComeInOrderAndVisibleOnesFirst() {
        let deliveries = makeDeliveries(), queue = OperationQueue()
        let works = (0 ..< 30).map { _ in LoomImageWork(queue: queue, deliveries: deliveries) }
        var order: [Int] = []
        for (index, work) in works.enumerated() {
            work.setVisible(index % 2 == 0)
            work.deliver { order.append(index) }
        }
        XCTAssertEqual(turns.count, 1)
        turn()
        XCTAssertEqual(order, Array(stride(from: 0, to: 24, by: 2)))
        XCTAssertEqual(commits, 1)
        turn()
        XCTAssertEqual(Array(order.dropFirst(12)), [24, 26, 28] + Array(stride(from: 1, to: 19, by: 2)))
        turn()
        XCTAssertEqual(Array(order.dropFirst(24)), [19, 21, 23, 25, 27, 29])
        XCTAssertEqual(commits, 3)
        XCTAssertTrue(turns.isEmpty)
        XCTAssertEqual(deliveries.count, 0)
    }

    func testANewerDeliveryKeepsThePlaceOfTheOneItReplaces() {
        let deliveries = makeDeliveries(), queue = OperationQueue()
        let first = LoomImageWork(queue: queue, deliveries: deliveries), second = LoomImageWork(queue: queue, deliveries: deliveries)
        var order: [String] = []
        first.deliver { order.append("stale") }
        second.deliver { order.append("second") }
        first.deliver { order.append("first") }
        turn()
        XCTAssertEqual(order, ["first", "second"])
    }

    func testCancelledWorkIsNotDelivered() {
        let deliveries = makeDeliveries()
        let work = LoomImageWork(queue: OperationQueue(), deliveries: deliveries)
        work.deliver { XCTFail("cancelled") }
        work.cancel()
        work.deliver { XCTFail("cancelled") }
        XCTAssertEqual(deliveries.count, 0)
        turn()
        XCTAssertTrue(work.cancelled)
    }

    func testWorkSubmittedWhileATransformRunsIsNotLost() {
        let queue = OperationQueue()
        let work = LoomImageWork(queue: queue, deliveries: makeDeliveries())
        var steps: [Int] = []
        work.submit(final: false) {
            steps.append(1)
            work.submit(final: false) { steps.append(2) }
            work.submit(final: true) { steps.append(3) }
            work.submit(final: true) { steps.append(4) }
        }
        queue.waitUntilAllOperationsAreFinished()
        XCTAssertEqual(steps, [1, 3])
    }

    func testActionsAddedTogetherRunInOneCommit() {
        let batch = LoomActionBatch(schedule: { self.turns.append($0) }, commit: { self.commits += 1; $0() })
        var order: [Int] = []
        for index in 0 ..< 5 { batch.add { order.append(index); if index == 0 { batch.add { order.append(9) } } } }
        XCTAssertEqual(turns.count, 1)
        turn()
        XCTAssertEqual(order, [0, 1, 2, 3, 4])
        XCTAssertEqual(commits, 1)
        turn()
        XCTAssertEqual(order.last, 9)
        XCTAssertEqual(commits, 2)
    }
}
