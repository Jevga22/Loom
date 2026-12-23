import Foundation
import XCTest
@testable import LoomCore
@testable import LoomCoreAnimation
@testable import LoomUI

private class StubPausableLayer: LoomPausableLayer {
    var frame = CGRect.zero
    var bounds = CGRect.zero
    var isHidden = false
    var hasParentLayer = true
    var holdsAnimations = false
    var pauses = 0
    var visits = 0
    var animations: [String: LoomPausableAnimation] = [:]
    var children: [LoomPausableLayer] = []
    var animationNames: [String] { animations.keys.sorted() }

    init(_ animations: [String: LoomPausableAnimation] = [:], children: [LoomPausableLayer] = []) {
        self.animations = animations
        self.children = children
    }

    func removeFromSuperlayer() {}
    func pauseAnimations() {
        holdsAnimations = true
        pauses += 1
    }
    func resumeAnimations() { holdsAnimations = false }
    func resetAnimations() { holdsAnimations = false }
    func holdAnimations(at time: Double) { holdsAnimations = true }
    func timingTracks(for keys: [String]) -> [LoomAnimationTimingTrack] { [] }
    func pausableAnimation(named name: String) -> LoomPausableAnimation? { animations[name] }
    func removeAnimation(named name: String) { animations[name] = nil }
    func forEachPausableChild(_ body: (LoomPausableLayer) -> Void) {
        visits += 1
        children.forEach(body)
    }
}

private final class StubMarkedLayer: StubPausableLayer, LoomPauseMarkedLayer {
    var inactivePauseMark: UInt32 = 0
}

private final class StubStore: LoomPausedLayerStore {
    var paused: [LoomPausableLayer] = []

    func holdsPaused(_ layer: LoomPausableLayer) -> Bool { paused.contains { $0 === layer } }
    func notePaused(_ layer: LoomPausableLayer) { paused.append(layer) }
}

final class InactivePauseTreeTests: XCTestCase {
    private let forever = LoomPausableAnimation(repeatsForever: true, isRemovedOnCompletion: false)
    private let once = LoomPausableAnimation(repeatsForever: false, isRemovedOnCompletion: true)
    private let kept = LoomPausableAnimation(repeatsForever: false, isRemovedOnCompletion: false)

    func testPausesTheTopmostRepeatingLayersOnce() {
        let inner = StubPausableLayer(["pulse": forever])
        let outer = StubPausableLayer(["spin": forever], children: [inner])
        let still = StubPausableLayer(["fade": once])
        let root = StubPausableLayer(children: [outer, still])
        let store = StubStore()
        LoomInactivePauseTree.pauseRepeating(in: root, store: store)
        LoomInactivePauseTree.pauseRepeating(in: root, store: store)
        XCTAssertEqual(outer.pauses, 1)
        XCTAssertEqual(inner.pauses, 0)
        XCTAssertEqual(still.pauses, 0)
        XCTAssertEqual(store.paused.count, 1)
    }

    func testWalksPastALayerHeldBySomeoneElse() {
        let inner = StubPausableLayer(["pulse": forever])
        let held = StubPausableLayer(["spin": forever], children: [inner])
        held.holdsAnimations = true
        let store = StubStore()
        LoomInactivePauseTree.pauseRepeating(in: held, store: store)
        XCTAssertEqual(held.pauses, 0)
        XCTAssertEqual(inner.pauses, 1)
        XCTAssertFalse(store.holdsPaused(held))
    }

    func testAMarkVisitsEachMarkedLayerOnce() {
        let layer = StubMarkedLayer()
        let store = StubStore()
        LoomInactivePauseTree.pauseRepeating(in: layer, mark: 1, store: store)
        LoomInactivePauseTree.pauseRepeating(in: layer, mark: 1, store: store)
        XCTAssertEqual(layer.visits, 1)
        LoomInactivePauseTree.pauseRepeating(in: layer, mark: 2, store: store)
        LoomInactivePauseTree.pauseRepeating(in: layer, store: store)
        XCTAssertEqual(layer.visits, 3)
        XCTAssertEqual(layer.inactivePauseMark, 2)
    }

    func testRemovesOnlyAnimationsThatWouldStall() {
        let child = StubPausableLayer(["appear": kept, "custom": kept])
        let root = StubPausableLayer(["spin": forever, "opacity": once], children: [child])
        LoomInactivePauseTree.removeStalledAnimations(in: root)
        XCTAssertEqual(root.animationNames, ["spin"])
        XCTAssertEqual(child.animationNames, ["custom"])
    }

    func testRepeatsForeverLooksAtEveryAnimation() {
        XCTAssertTrue(LoomInactivePauseTree.repeatsForever(StubPausableLayer(["a": once, "b": forever])))
        XCTAssertFalse(LoomInactivePauseTree.repeatsForever(StubPausableLayer(["a": once])))
        XCTAssertFalse(LoomInactivePauseTree.repeatsForever(StubPausableLayer()))
    }
}
