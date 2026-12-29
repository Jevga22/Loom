import XCTest
import LoomCoreAnimation

final class AnimationTimelineTests: XCTestCase {
    func testCommitCoalescesEachLayerPropertyAndRendersOneAtomicBatch() throws {
        var batches = [[LoomAnimationUpdate]]()
        let timeline = LoomAnimationTimeline { updates in
            for update in updates {
                XCTAssertEqual(update.layer.presentation[update.property], update.value)
                XCTAssertEqual(update.layer.model, update.layer.presentation)
            }
            batches.append(updates)
        }
        let first = timeline.makeLayer()
        let second = timeline.makeLayer()
        var discarded = [Bool]()
        timeline.commit(at: 0) {
            $0.set(first, .positionX, to: -100) { finished in
                XCTAssertEqual(batches.count, 1)
                discarded.append(finished)
            }
            $0.set(second, .positionX, to: 40)
            $0.set(first, .opacity, to: 0.25)
            $0.set(first, .positionX, to: 12)
            XCTAssertEqual(first.model, LoomLayerState())
            XCTAssertTrue(batches.isEmpty)
        }
        XCTAssertEqual(discarded, [false])
        XCTAssertEqual(batches.count, 1)
        let batch = try XCTUnwrap(batches.first)
        XCTAssertEqual(batch.count, 3)
        XCTAssertEqual(batch.filter { $0.layer === first && $0.property == .positionX }.map(\.value), [12])
        XCTAssertEqual(batch.filter { $0.layer === first && $0.property == .opacity }.map(\.value), [0.25])
        XCTAssertEqual(batch.filter { $0.layer === second && $0.property == .positionX }.map(\.value), [40])
    }
}
