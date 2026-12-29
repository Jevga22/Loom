import XCTest
@testable import LoomCore

final class ChartStackedSamplingTests: XCTestCase {
    private func series(_ values: [Double]) -> ChartSeries {
        ChartSeries(id: "", name: "", color: nil, darkColor: nil, values: values)
    }

    func testBudgetsPreserveOrderAndExactSparseOutput() {
        let x = (0..<135).map(Double.init)
        let rows = [series(x.map { $0.truncatingRemainder(dividingBy: 7) }), series(x)]
        for count in [1, 15, 16, 17, 18, 19, 34, 128] {
            let window = 3..<(count + 3)
            for budget in [Int.min, 16, 17, 18, 31, 32, Int.max] {
                let result = ChartMath.decimateStacked(x: x, series: rows, weights: [], window: window, maxBuckets: budget, normalized: false)
                XCTAssertEqual(result.xs.count, min(count, max(16, budget)))
                XCTAssertEqual(result.xs.first, x[3])
                XCTAssertEqual(result.xs.last, x[count + 2])
                XCTAssertTrue(zip(result.xs, result.xs.dropFirst()).allSatisfy(<))
                XCTAssertTrue(result.bands.allSatisfy { $0.count == result.xs.count })
                if count <= max(16, budget) { XCTAssertEqual(result.xs, Array(x[window])) }
            }
        }
    }
}
