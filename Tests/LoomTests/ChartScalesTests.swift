import XCTest
@testable import LoomCore

final class ChartScalesTests: XCTestCase {
    private let data = ChartData(x: [1, 2, 3, 4], series: [
        ChartSeries(id: "a", name: "Views", color: nil, darkColor: nil, values: [100, 220, 180, 400]),
        ChartSeries(id: "b", name: "Shares", color: nil, darkColor: nil, values: [1, 4, 2, 9]),
    ])

    private func scales(_ type: ChartType = .line, _ fields: [String: Value] = [:], visible: [Bool] = [true, true],
                        range: ClosedRange<Double> = 0...1) -> ChartScales {
        ChartScales(data: data, type: type, options: ChartOptions.parse(.record(fields)), visible: visible, range: range, plotHeight: 200)
    }

    func testOneAxisCoversEveryVisibleSeries() {
        let both = scales()
        XCTAssertNil(both.right)
        XCTAssertLessThanOrEqual(both.left.range.lowerBound, 1)
        XCTAssertGreaterThanOrEqual(both.left.range.upperBound, 400)
        XCTAssertFalse(both.leftTicks.isEmpty)
        XCTAssertTrue(both.rightTicks.isEmpty)
        XCTAssertLessThan(scales(visible: [false, true]).left.range.upperBound, 100)
    }

    func testDualAxisTicksShareTheirHeights() throws {
        let dual = scales(.line, ["dualAxis": .bool(true)])
        let right = try XCTUnwrap(dual.right)
        XCTAssertGreaterThanOrEqual(dual.left.range.upperBound, 400)
        XCTAssertGreaterThanOrEqual(right.range.upperBound, 9)
        XCTAssertLessThan(right.range.upperBound, 100)
        XCTAssertEqual(dual.leftTicks.count, dual.rightTicks.count)
        for (left, right) in zip(dual.leftTicks, dual.rightTicks) {
            XCTAssertEqual(left.normalizedY, right.normalizedY, accuracy: 1e-9)
        }
    }

    func testRateRepeatsTheLeftTicksInAnotherCurrency() {
        let money = scales(.line, ["currency": .string("TON"), "rate": .double(0.013)])
        XCTAssertNil(money.right)
        XCTAssertEqual(money.rightTicks.map(\.value), money.leftTicks.map(\.value))
        XCTAssertNotEqual(money.rightTicks.map(\.label), money.leftTicks.map(\.label))
        XCTAssertTrue(scales(.line, ["currency": .string("TON")]).rightTicks.isEmpty)
        XCTAssertTrue(scales(.line, ["rate": .double(0.013)]).rightTicks.isEmpty)
    }

    func testConvertedLabelsOfADualChartFollowTheLeftAxis() throws {
        let money: [String: Value] = ["currency": .string("XTR"), "rate": .double(0.013)]
        let plot = CGRect(x: 16, y: 40, width: 300, height: 200)
        func heights(_ ticks: [ChartYTick], _ range: ClosedRange<Double>) throws -> [CGFloat] {
            try ticks.map { try XCTUnwrap(ChartAxisLayout.yTickLabelFrame(value: $0.value, range: range, plotRect: plot, labelSize: .zero, rightAligned: true)).minY }
        }
        for type in [ChartType.line, .step] {
            let dual = scales(type, money.merging(["dualAxis": .bool(true)]) { $1 })
            let right = try XCTUnwrap(dual.right)
            XCTAssertNotEqual(right.range, dual.left.range, "\(type)")
            XCTAssertEqual(dual.rightTicks.map(\.label), dual.leftTicks.map { ChartMath.formatUsd($0.value, currency: "XTR", rate: 0.013) }, "\(type)")
            for (left, converted) in zip(try heights(dual.leftTicks, dual.left.range), try heights(dual.rightTicks, right.range)) {
                XCTAssertEqual(left, converted, accuracy: 0.001, "\(type)")
            }
        }
    }

    func testPercentChartsRunToAHundred() {
        XCTAssertEqual(scales(.percent).left.range, 0...100)
    }

    func testEqualityFollowsEverythingTheTicksDependOn() {
        XCTAssertEqual(scales(), scales())
        XCTAssertNotEqual(scales(), scales(visible: [false, true]))
        XCTAssertNotEqual(scales(), scales(range: 0...0.4))
        XCTAssertNotEqual(scales(.line, ["currency": .string("TON")]), scales(.line, ["currency": .string("XTR")]))
        XCTAssertNotEqual(scales(.line, ["currency": .string("TON")]), scales(.line, ["currency": .string("TON"), "rate": .double(2)]))
    }
}
