import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class ChartValueAxesTests: XCTestCase {
    private let plot = CGRect(x: 16, y: 40, width: 200, height: 100)
    private let leftTicks = [0.0, 5, 10].map { ChartYTick(value: $0, normalizedY: 0, label: "\(Int($0))") }
    private let rightTicks = [0.0, 25, 100].map { ChartYTick(value: $0, normalizedY: 0, label: "\(Int($0))") }

    private func axes(_ type: ChartType = .line, dual: Bool = false, leftVisible: Bool = true, right: ClosedRange<Double>? = nil,
                      currency: String = "", series: Int = 2) -> ChartValueAxes {
        ChartVerticalAxis(plotRect: plot, left: 0...10, right: right, leftTicks: leftTicks, rightTicks: dual ? rightTicks : [], type: type,
                          dualAxis: dual, leftVisible: leftVisible, themeIdentity: 1, space: 0, scale: 2, currency: currency)
            .drawing(seriesCount: series)
    }

    func testASingleAxisDrawsItsGridAndGrayLabels() {
        let axes = axes()
        XCTAssertEqual(axes.lines, [CGRect(x: 16, y: 89.75, width: 200, height: 0.5), CGRect(x: 16, y: 39.75, width: 200, height: 0.5)])
        XCTAssertEqual(axes.baseline, CGRect(x: 16, y: 139.75, width: 200, height: 0.5))
        XCTAssertEqual(axes.line, .grid)
        XCTAssertEqual(axes.baselineLine, .baseline)
        XCTAssertNil(axes.left.seriesIndex)
        XCTAssertEqual(axes.left.ticks, leftTicks)
        XCTAssertTrue(axes.right.ticks.isEmpty)
        XCTAssertEqual(axes.right.range, 0...10)
    }

    func testBarsUseTheBarLineForTheGridAndTheBaseline() {
        XCTAssertEqual(axes(.bars).line, .barGrid)
        XCTAssertEqual(axes(.bars).baselineLine, .barGrid)
    }

    func testBothAxesTakeTheirSeriesAndTheGridFollowsTheVisibleOne() {
        let both = axes(dual: true, right: 0...100)
        XCTAssertEqual(both.left.seriesIndex, 0)
        XCTAssertEqual(both.right.seriesIndex, 1)
        XCTAssertEqual(both.right.range, 0...100)
        XCTAssertEqual(both.lines.map(\.minY), [89.75, 39.75])
        XCTAssertEqual(axes(dual: true, leftVisible: false, right: 0...100).lines.map(\.minY), [114.75, 39.75])
        XCTAssertNil(axes(dual: true, right: 0...100, series: 1).right.seriesIndex)
    }

    func testOnlyTheLeftLabelsCarryTheCurrency() {
        let axes = axes(dual: true, right: 0...100, currency: "TON")
        XCTAssertEqual(axes.left.currency, "TON")
        XCTAssertEqual(axes.right.currency, "")
    }

    func testLabelsStandAboveTheirLinesAtTheEdgeOfTheirAxis() {
        let axes = axes(dual: true, right: 0...100), size = CGSize(width: 30, height: 15)
        XCTAssertEqual(axes.left.labelFrame(leftTicks[1], size: size), CGRect(x: 16, y: 71, width: 30, height: 15))
        XCTAssertEqual(axes.right.labelFrame(rightTicks[1], size: size), CGRect(x: 186, y: 96, width: 30, height: 15))
        XCTAssertNil(axes.left.labelFrame(ChartYTick(value: 11, normalizedY: 0, label: "11"), size: size))
        XCTAssertNil(axes.left.labelFrame(ChartYTick(value: -1, normalizedY: 0, label: "-1"), size: size))
    }
}
