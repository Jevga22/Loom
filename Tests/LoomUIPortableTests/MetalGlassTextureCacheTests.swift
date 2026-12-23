import XCTest
@testable import LoomUI

final class MetalGlassTextureCacheTests: XCTestCase {
    func testBudgetTracksPassBytesAndEvictsOldestIdleEntries() {
        var cache = LoomTextureCache<String>(floor: 10)
        XCTAssertEqual(cache.budget, 10)
        XCTAssertTrue(cache.insert("a", "A", bytes: 4).isEmpty)
        XCTAssertTrue(cache.insert("b", "B", bytes: 4).isEmpty)
        cache.beginPass()
        XCTAssertEqual(cache.value("a"), "A")
        let token = cache.submit()
        XCTAssertTrue(cache.insert("c", "C", bytes: 6).isEmpty)
        cache.complete(token)
        cache.beginPass()
        let evicted = cache.insert("d", "D", bytes: 8)
        XCTAssertEqual(evicted, ["B"])
        XCTAssertNil(cache.value("b"))
        XCTAssertEqual(cache.value("a"), "A")
        XCTAssertEqual(cache.value("c"), "C")
        XCTAssertEqual(cache.value("d"), "D")
    }

    func testRemoveIdleRespectsPendingSubmissionsAndResetsPassBytes() {
        var cache = LoomTextureCache<Int>(floor: 4)
        _ = cache.insert("a", 1, bytes: 3)
        let first = cache.submit()
        _ = cache.insert("b", 2, bytes: 3)
        let second = cache.submit()
        XCTAssertTrue(cache.removeIdle().isEmpty)
        XCTAssertEqual(cache.count, 2)
        cache.complete(first)
        XCTAssertEqual(cache.removeIdle(), [1])
        XCTAssertEqual(cache.count, 1)
        cache.complete(second)
        XCTAssertEqual(cache.removeIdle(), [2])
        XCTAssertEqual(cache.count, 0)
        XCTAssertEqual(cache.budget, 4)
    }

    func testReplacingExistingKeyEvictsOldValue() {
        var cache = LoomTextureCache<String>(floor: 20)
        XCTAssertTrue(cache.insert("k", "old", bytes: 5).isEmpty)
        XCTAssertEqual(cache.insert("k", "new", bytes: 7), ["old"])
        XCTAssertEqual(cache.bytes, 7)
        XCTAssertEqual(cache.value("k"), "new")
    }
}
