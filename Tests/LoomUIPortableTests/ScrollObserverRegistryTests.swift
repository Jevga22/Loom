import XCTest
import LoomCore
@testable import LoomUI

final class ScrollObserverRegistryTests: XCTestCase {
    func testAddAssignsMonotonicIDsAndPreservesStripsFlag() {
        var nextId = 0
        var observers: [LoomScrollObserverRegistry.Entry] = []

        let first = LoomScrollObserverRegistry.add(nextId: &nextId, observers: &observers, strips: false) { _ in }
        let second = LoomScrollObserverRegistry.add(nextId: &nextId, observers: &observers, strips: true) { _ in }

        XCTAssertEqual(first, 1)
        XCTAssertEqual(second, 2)
        XCTAssertEqual(nextId, 2)
        XCTAssertEqual(observers.count, 2)
        XCTAssertFalse(observers[0].strips)
        XCTAssertTrue(observers[1].strips)
    }

    func testRemoveDropsOnlyMatchingObserverAndHandlesMissingID() {
        var nextId = 0
        var observers: [LoomScrollObserverRegistry.Entry] = []

        let first = LoomScrollObserverRegistry.add(nextId: &nextId, observers: &observers) { _ in }
        let second = LoomScrollObserverRegistry.add(nextId: &nextId, observers: &observers, strips: true) { _ in }
        let third = LoomScrollObserverRegistry.add(nextId: &nextId, observers: &observers) { _ in }

        LoomScrollObserverRegistry.remove(id: 999, from: &observers)
        XCTAssertEqual(observers.map(\.id), [first, second, third])

        LoomScrollObserverRegistry.remove(id: second, from: &observers)
        XCTAssertEqual(observers.map(\.id), [first, third])

        LoomScrollObserverRegistry.remove(id: first, from: &observers)
        LoomScrollObserverRegistry.remove(id: third, from: &observers)
        XCTAssertTrue(observers.isEmpty)
    }
}
