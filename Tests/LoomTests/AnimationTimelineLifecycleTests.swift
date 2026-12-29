import LoomCoreAnimation
import XCTest

final class AnimationTimelineLifecycleTests: XCTestCase {
    private let linear = LoomAnimationTiming(kind: .timing("linear"), duration: 1, delay: 0)

    func testRemovedLayerRejectsStaleWritesAfterRecreation() {
        var updates: [LoomAnimationUpdate] = []
        let timeline = LoomAnimationTimeline { updates.append(contentsOf: $0) }
        let old = timeline.makeLayer()
        var cancelled: [Bool] = []
        timeline.commit(at: 0) {
            $0.set(old, .positionY, to: 10, timing: linear) { cancelled.append($0) }
        }
        timeline.remove(old)
        XCTAssertFalse(old.isAttached)
        XCTAssertFalse(timeline.hasAnimations)
        XCTAssertEqual(cancelled, [false])
        let model = old.model
        let presentation = old.presentation
        let fresh = timeline.makeLayer()
        XCTAssertFalse(old === fresh)
        updates.removeAll()
        var stale: [Bool] = []
        timeline.commit(at: 0) {
            $0.set(fresh, .positionY, to: 5, timing: linear)
            $0.set(old, .positionY, to: 99) { stale.append($0) }
        }
        timeline.remove(old)
        timeline.advance(to: 2)
        XCTAssertEqual(cancelled, [false])
        XCTAssertEqual(stale, [false])
        XCTAssertEqual(old.model, model)
        XCTAssertEqual(old.presentation, presentation)
        XCTAssertTrue(fresh.isAttached)
        XCTAssertEqual(fresh.presentation.positionY, 5)
        XCTAssertEqual(updates.map(\.value), [5])
        XCTAssertTrue(updates.first?.layer === fresh)
    }

    func testCompletionCanStartAnotherAnimationAtTheSameTime() {
        var rendered: [Double] = []
        let timeline = LoomAnimationTimeline { rendered += $0.map(\.value) }
        let layer = timeline.makeLayer()
        let timing = linear
        var completions: [Bool] = []
        timeline.commit(at: 0) {
            $0.set(layer, .positionX, to: 4, timing: timing) { finished in
                completions.append(finished)
                XCTAssertEqual(rendered, [4])
                timeline.commit(at: 1) {
                    $0.set(layer, .positionX, to: 8, timing: timing) { completions.append($0) }
                }
            }
        }
        timeline.advance(to: 1)
        XCTAssertEqual(completions, [true])
        XCTAssertEqual(layer.model.positionX, 8)
        XCTAssertEqual(layer.presentation.positionX, 4)
        XCTAssertTrue(timeline.hasAnimations)
        timeline.advance(to: 2)
        XCTAssertEqual(rendered, [4, 8])
        XCTAssertEqual(completions, [true, true])
        XCTAssertFalse(timeline.hasAnimations)
    }

    func testForeignTimelineCannotWriteOrRemoveLayer() {
        let owner = LoomAnimationTimeline()
        let foreign = LoomAnimationTimeline { _ in XCTFail("Rendered a foreign layer") }
        let layer = owner.makeLayer()
        var rejected: [Bool] = []
        owner.commit(at: 0) { $0.set(layer, .opacity, to: 0, timing: linear) }
        foreign.commit(at: 0) { $0.set(layer, .opacity, to: 0.25) { rejected.append($0) } }
        foreign.remove(layer)
        XCTAssertEqual(rejected, [false])
        XCTAssertTrue(layer.isAttached)
        XCTAssertEqual(layer.model.opacity, 0)
        XCTAssertEqual(layer.presentation.opacity, 1)
        owner.advance(to: 1)
        XCTAssertEqual(layer.presentation.opacity, 0)
    }

    func testRendererSubmissionsDrainInOrderAcrossNestedBatches() {
        var seen: [Double] = []
        var timeline: LoomAnimationTimeline!
        timeline = LoomAnimationTimeline { updates in
            guard let update = updates.first else { return }
            seen.append(update.value)
            if update.value == 1 {
                timeline.commit(at: 2) { $0.set(update.layer, .positionX, to: 2) }
                timeline.commit(at: 3) { $0.set(update.layer, .positionX, to: 3) }
            } else if update.value == 2 {
                timeline.commit(at: 4) { $0.set(update.layer, .positionX, to: 4) }
            }
        }
        let layer = timeline.makeLayer()
        timeline.commit(at: 1) { $0.set(layer, .positionX, to: 1) }
        XCTAssertEqual(seen, [1, 2, 3, 4])
        XCTAssertEqual(layer.presentation.positionX, 4)
        timeline = nil
    }
}
