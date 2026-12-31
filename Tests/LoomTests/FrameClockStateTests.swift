import LoomCoreAnimation
import XCTest

final class FrameClockStateTests: XCTestCase {
    func testRegistryThrottlesOrdersBracketsAndSnapshotsReentrantly() {
        let registry = LoomFrameClockRegistry()
        var events: [String] = []
        var sharedFlags: [Bool] = []
        var secondId = -1

        let firstId = registry.add(maxFps: 10, fast: false) { dt in
            events.append("1:\(String(format: "%.2f", dt))")
            registry.remove(secondId)
        }
        secondId = registry.add(maxFps: 0, fast: true) { dt in
            events.append("2:\(String(format: "%.2f", dt))")
        }

        XCTAssertEqual(registry.count, 2)
        XCTAssertTrue(registry.wantsFast)

        var traceTags: [String] = []
        registry.deliver(
            at: 10.0,
            ordered: true,
            bracket: { shared, body in
                sharedFlags.append(shared)
                body()
            },
            onSubscriberTick: { id, fast, run in
                traceTags.append("\(id)\(fast ? "f" : "")")
                run()
            },
            afterTicks: {
                events.append("after")
            }
        )

        XCTAssertEqual(sharedFlags, [true])
        XCTAssertEqual(traceTags, ["\(firstId)", "\(secondId)f"])
        XCTAssertEqual(events, ["1:0.00", "2:0.00", "after"])
        XCTAssertEqual(registry.count, 1)
        XCTAssertFalse(registry.wantsFast)

        events.removeAll()
        registry.deliver(at: 10.089, ordered: true, bracket: { shared, body in
            sharedFlags.append(shared)
            body()
        })
        XCTAssertEqual(sharedFlags, [true, false])
        XCTAssertTrue(events.isEmpty)

        registry.deliver(at: 10.091, ordered: true)
        XCTAssertEqual(events, ["1:0.09"])

        events.removeAll()
        registry.resetLastTimestamps(to: 20.0)
        registry.deliver(at: 20.05, ordered: true)
        XCTAssertTrue(events.isEmpty)

        registry.deliver(at: 20.10, ordered: true)
        XCTAssertEqual(events, ["1:0.10"])
    }

    func testNestedDeliverySeesReplacementsWhileTheOuterSnapshotKeepsRemovedTicks() {
        let registry = LoomFrameClockRegistry()
        var events: [String] = []
        var first = -1, second = -1
        first = registry.add(maxFps: 0) { [unowned registry] _ in
            events.append("first")
            registry.remove(first)
            registry.remove(second)
            registry.remove(second)
            XCTAssertFalse(registry.wantsFast)
            _ = registry.add(maxFps: 0) { _ in events.append("new") }
            registry.deliver(at: 1, ordered: false)
        }
        second = registry.add(maxFps: 0, fast: true) { _ in events.append("second") }
        _ = registry.add(maxFps: 10) { _ in events.append("last") }
        registry.deliver(at: 1, ordered: true, afterTicks: { events.append("after") })
        XCTAssertEqual(events, ["first", "last", "new", "second", "after"])
        XCTAssertEqual(registry.count, 2)
        registry.deliver(at: 1.01, ordered: true)
        XCTAssertEqual(events.last, "new")
        XCTAssertEqual(events.count, 6)
    }

    func testBracketKeepsItsSnapshotAcrossRepeatedAndSkippedBodies() {
        let registry = LoomFrameClockRegistry()
        var steps: [Double] = []
        let id = registry.add(maxFps: 0, initialTimestamp: 1) { steps.append($0) }
        registry.deliver(at: 2, ordered: true, bracket: { _, _ in })
        registry.deliver(at: 3, ordered: true, bracket: { shared, body in
            XCTAssertFalse(shared)
            registry.remove(id)
            XCTAssertNil(registry.nextTick(after: 3))
            body()
            body()
        })
        XCTAssertEqual(steps, [2, 0])
        XCTAssertTrue(registry.isEmpty)
    }

    func testNextTickIsTheEarliestTimeASubscriberMayRun() {
        let registry = LoomFrameClockRegistry()
        var passed: [Double] = []
        XCTAssertNil(registry.nextTick(after: 0))
        let capped = registry.add(maxFps: 10, initialTimestamp: 0) { passed.append($0) }
        XCTAssertEqual(registry.nextTick(after: 0) ?? 0, 0.09, accuracy: 1e-9)
        registry.deliver(at: 0.05, ordered: true)
        XCTAssertEqual(passed, [])
        registry.deliver(at: 0.1, ordered: true)
        XCTAssertEqual(passed, [0.1])
        XCTAssertEqual(registry.nextTick(after: 0.12) ?? 0, 0.19, accuracy: 1e-9)

        _ = registry.add(maxFps: 1) { _ in }
        XCTAssertEqual(registry.nextTick(after: 0.12), 0.12)
        registry.deliver(at: 0.12, ordered: true)
        XCTAssertEqual(registry.nextTick(after: 0.12) ?? 0, 0.19, accuracy: 1e-9)
        registry.remove(capped)
        XCTAssertEqual(registry.nextTick(after: 0.12) ?? 0, 1.02, accuracy: 1e-9)
        _ = registry.add(maxFps: 0, initialTimestamp: 0.12) { _ in }
        XCTAssertEqual(registry.nextTick(after: 0.12), 0.12)
    }

    func testAPauseCountsForTheRateButNotForTheStep() {
        let registry = LoomFrameClockRegistry()
        var passed: [Double] = []
        _ = registry.add(maxFps: 10, initialTimestamp: 0.1) { passed.append($0) }
        registry.pause(for: 0.02)
        registry.deliver(at: 0.2, ordered: true)
        registry.deliver(at: 0.3, ordered: true)
        XCTAssertEqual(passed.count, 2)
        XCTAssertEqual(passed.first ?? 0, 0.08, accuracy: 1e-9)
        XCTAssertEqual(passed.last ?? 0, 0.1, accuracy: 1e-9)
    }
}
