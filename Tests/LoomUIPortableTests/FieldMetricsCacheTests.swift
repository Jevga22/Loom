import XCTest
@testable import LoomUI

final class FieldMetricsCacheTests: XCTestCase {
    private let cache = FieldMetricsCache(limit: 2)
    private var measured: [String] = []

    private func height(_ name: String, _ size: CGFloat, _ height: CGFloat? = 20) -> CGFloat? {
        cache.metrics(name: name, size: size) {
            measured.append("\(name) \(Int(size))")
            return height.map { ($0, 4) }
        }?.height
    }

    func testAFontIsMeasuredOncePerSize() {
        XCTAssertEqual(height("A", 13), 20)
        XCTAssertEqual(height("A", 13, 99), 20)
        XCTAssertEqual(height("A", 14, 22), 22)
        XCTAssertEqual(measured, ["A 13", "A 14"])
    }

    func testAMissingMeasurementIsTriedAgain() {
        XCTAssertNil(height("A", 13, nil))
        XCTAssertEqual(cache.count, 0)
        XCTAssertEqual(height("A", 13), 20)
        XCTAssertEqual(measured, ["A 13", "A 13"])
    }

    func testTheCacheStartsOverPastItsLimit() {
        for size in [10, 11, 12] { _ = height("A", CGFloat(size)) }
        XCTAssertEqual(cache.count, 3)
        _ = height("A", 13)
        XCTAssertEqual(cache.count, 1)
        _ = height("A", 10)
        XCTAssertEqual(measured.last, "A 10")
    }
}
