import XCTest
@testable import LoomCore

final class ChartTooltipTests: XCTestCase {
    private let data = ChartData(x: [1, 2.5], series: [
        ChartSeries(id: "a", name: "Joined", color: nil, darkColor: nil, values: [30, 10]),
        ChartSeries(id: "b", name: "Left", color: nil, darkColor: nil, values: [-5, 20]),
        ChartSeries(id: "c", name: "Muted", color: nil, darkColor: nil, values: [70, 10]),
    ])

    private func options(_ fields: [String: Value] = [:]) -> ChartOptions { ChartOptions.parse(.record(fields)) }

    private func tooltip(_ type: ChartType, _ fields: [String: Value] = [:], visible: [Bool] = [true, true, true], zoomed: Bool = false, index: Int = 0) -> ChartTooltip? {
        ChartTooltip(data: data, type: type, options: options(fields), visible: visible, zoomed: zoomed, index: index)
    }

    func testRowsFollowTheVisibleSeries() throws {
        let line = try XCTUnwrap(tooltip(.line, visible: [true, false, true]))
        XCTAssertEqual(line.rows.map(\.label), ["Joined", "Muted"])
        XCTAssertEqual(line.rows.map(\.value), ["30", "70"])
        XCTAssertEqual(line.rows.map(\.tone), [.series(0), .series(2)])
        XCTAssertEqual(line.title, ChartMath.formatDetailDate(1))
        XCTAssertFalse(line.showsShares)
        XCTAssertNil(tooltip(.line, visible: [false, false, false]))
        XCTAssertNil(tooltip(.line, index: 2))
        XCTAssertNil(tooltip(.line, index: -1))
    }

    func testPercentSharesIgnoreNegativeValues() throws {
        let percent = try XCTUnwrap(tooltip(.percent))
        XCTAssertEqual(percent.rows.map(\.share), ["30%", "0%", "70%"])
        XCTAssertTrue(percent.showsShares)
    }

    func testStackedBarsAddATotalOnlyForSeveralSeries() throws {
        let strings: [String: Value] = ["strings": .record(["total": .string("Total")])]
        let total = try XCTUnwrap(tooltip(.stackedBars, strings)?.rows.last)
        XCTAssertEqual(total.value, "100")
        XCTAssertEqual(total.tone, .text)
        XCTAssertEqual(tooltip(.stackedBars, strings, visible: [true, false, false])?.rows.count, 1)
        XCTAssertEqual(tooltip(.bars, strings)?.rows.count, 3)
    }

    func testCurrencyReplacesTheSeriesRows() throws {
        let rows = try XCTUnwrap(tooltip(.bars, ["currency": .string("XTR"), "rate": .double(0.013)])).rows
        XCTAssertEqual(rows.count, 2)
        XCTAssertEqual(rows[0].label, options().strings.revenueXtr)
        XCTAssertEqual(rows[0].currency, "XTR")
        XCTAssertEqual(rows[0].tone, .series(0))
        XCTAssertEqual(rows[1].value, ChartMath.formatUsd(30, currency: "XTR", rate: 0.013))
        XCTAssertEqual(rows[1].tone, .text)
        XCTAssertEqual(tooltip(.bars, ["currency": .string("TON")])?.rows.map(\.label), [options().strings.revenueTon])
    }

    func testStepTitleIsAnHourUnlessTheChartHasTwoAxes() {
        XCTAssertEqual(tooltip(.step, index: 1)?.title, "2:00")
        XCTAssertEqual(tooltip(.step, ["dualAxis": .bool(true)])?.title, ChartMath.formatDetailDate(1))
    }

    func testTitleFollowsTheHorizontalFormat() {
        let days = ChartData(x: [1_704_067_200, 1_704_153_600], series: [
            ChartSeries(id: "a", name: "Views", color: nil, darkColor: nil, values: [30, 10])
        ])
        let date = ChartMath.formatDetailDate(1_704_153_600)
        for format in ["auto", "day"] {
            let step = ChartTooltip(data: days, type: .step, options: options(["xFormat": .string(format)]), visible: [true], zoomed: false, index: 1)
            XCTAssertEqual(step?.title, date, format)
        }
        let hours: [String: Value] = ["xFormat": "timeOfDay"]
        XCTAssertEqual(tooltip(.line, hours, index: 1)?.title, "2:00")
        XCTAssertEqual(tooltip(.bars, hours, zoomed: true)?.title, "1:00")
        XCTAssertEqual(tooltip(.step, ["xFormat": "timeOfDay", "dualAxis": true], zoomed: true, index: 1)?.title, "2:00")
    }

    func testArrowMarksChartsThatOpenOnClick() {
        XCTAssertEqual(tooltip(.line)?.showsArrow, false)
        XCTAssertEqual(tooltip(.line, ["zoomable": .bool(true)])?.showsArrow, true)
        XCTAssertEqual(tooltip(.line, ["zoomable": .bool(true)], zoomed: true)?.showsArrow, false)
        XCTAssertEqual(tooltip(.percent, ["zoomToPie": .bool(true)])?.showsArrow, true)
        XCTAssertEqual(tooltip(.area, ["zoomToPie": .bool(true)])?.showsArrow, false)
    }

    func testPieTooltipOfATonChartShowsTonRatherThanNanotons() throws {
        let row = try XCTUnwrap(ChartTooltip(data: data, options: options(["currency": .string("TON")]), zoomed: false, pieSeries: 0, sum: 1_500_000_000)?.rows.first)
        XCTAssertEqual(row.value, "1.5")
        XCTAssertEqual(row.currency, "TON")
    }

    func testPieShowsOneSeriesWithoutATitle() throws {
        let pie = try XCTUnwrap(ChartTooltip(data: data, options: options(), zoomed: true, pieSeries: 2, sum: 80))
        XCTAssertEqual(pie.title, "")
        XCTAssertEqual(pie.rows.map(\.label), ["Muted"])
        XCTAssertEqual(pie.rows.map(\.value), ["80"])
        XCTAssertNil(ChartTooltip(data: data, options: options(), zoomed: true, pieSeries: 3, sum: 80))
    }

    func testLayoutPlacesColumnsAndRows() throws {
        let percent = try XCTUnwrap(tooltip(.percent))
        let plain = ChartTooltipLayout(percent, glass: false, titleWidth: 90, labelWidths: [40, 20, 35], valueWidths: [14, 7, 14.5])
        XCTAssertEqual(plain.size, CGSize(width: 174, height: 88))
        XCTAssertEqual([plain.titleX, plain.labelX, plain.shareTrailing, plain.valueTrailing, plain.arrowX], [12, 57, 43, 162, 158])
        XCTAssertEqual([plain.titleY, plain.rowY(0), plain.rowY(2)], [8, 26, 62])
        XCTAssertEqual(plain.cornerRadius, 5)
        let glass = ChartTooltipLayout(percent, glass: true, titleWidth: 10, labelWidths: [40, 20, 35], valueWidths: [14, 7, 14])
        XCTAssertEqual(glass.size, CGSize(width: 151, height: 92))
        XCTAssertEqual(glass.cornerRadius, 14)
    }

    func testLayoutWithoutAHeaderStartsAtTheTop() throws {
        let pie = try XCTUnwrap(ChartTooltip(data: data, options: options(), zoomed: true, pieSeries: 0, sum: 1))
        let layout = ChartTooltipLayout(pie, glass: false, titleWidth: 0, labelWidths: [10], valueWidths: [5])
        XCTAssertEqual(layout.rowY(0), 8)
        XCTAssertEqual(layout.size, CGSize(width: 89, height: 34))
    }

    func testLongLabelsStayClearOfTheValues() throws {
        let content = try XCTUnwrap(tooltip(.bars, ["currency": .string("TON"), "rate": .double(5)]))
        let labels: [CGFloat] = [90, 100]
        let values: [CGFloat] = [20, 35]
        for glass in [false, true] {
            let layout = ChartTooltipLayout(content, glass: glass, titleWidth: 70, labelWidths: labels, valueWidths: values)
            for (label, value) in zip(labels, values) {
                XCTAssertGreaterThanOrEqual(layout.valueTrailing - value - (layout.labelX + label), 8)
            }
        }
    }

    func testCurrencyIconWidensTheValueColumn() throws {
        let content = try XCTUnwrap(tooltip(.bars, ["currency": .string("TON")]))
        let layout = ChartTooltipLayout(content, glass: false, titleWidth: 0, labelWidths: [10], valueWidths: [20])
        XCTAssertEqual(layout.size.width, 24 + 60 + 20 + ChartTooltipLayout.currencyAdvance)
    }

    func testTooltipStaysInsideTheChart() {
        XCTAssertEqual(ChartTooltipLayout.originX(anchor: 200, width: 100, containerWidth: 300), 92)
        XCTAssertEqual(ChartTooltipLayout.originX(anchor: 50, width: 100, containerWidth: 300), 58)
        XCTAssertEqual(ChartTooltipLayout.originX(anchor: 90, width: 100, containerWidth: 180), 80)
        XCTAssertEqual(ChartTooltipLayout.originX(anchor: 10, width: 100, containerWidth: 60), 0)
    }

    func testPercentSharesPreserveHalfUpRoundingForNormalSums() throws {
        let normal = ChartData(x: [1], series: [
            ChartSeries(id: "a", name: "A", color: nil, darkColor: nil, values: [3]),
            ChartSeries(id: "b", name: "B", color: nil, darkColor: nil, values: [5]),
        ])
        let normalTip = try XCTUnwrap(ChartTooltip(data: normal, type: .percent, options: options(), visible: [true, true], zoomed: false, index: 0))
        XCTAssertEqual(normalTip.rows.map(\.share), ["38%", "63%"])
    }

    func testTooltipHandlesExtremePercentSharesNonFiniteValuesAndShortSeries() throws {
        let large = ChartData(x: [1], series: [
            ChartSeries(id: "a", name: "A", color: nil, darkColor: nil, values: [1e308]),
            ChartSeries(id: "b", name: "B", color: nil, darkColor: nil, values: [1e308]),
        ])
        let largeTip = try XCTUnwrap(ChartTooltip(data: large, type: .percent, options: options(), visible: [true, true], zoomed: false, index: 0))
        XCTAssertEqual(largeTip.rows.map(\.share), ["50%", "50%"])

        let nonFinite = ChartData(x: [1], series: [
            ChartSeries(id: "a", name: "A", color: nil, darkColor: nil, values: [.infinity]),
            ChartSeries(id: "b", name: "B", color: nil, darkColor: nil, values: [10]),
        ])
        let nonFiniteTip = try XCTUnwrap(ChartTooltip(data: nonFinite, type: .percent, options: options(), visible: [true, true], zoomed: false, index: 0))
        XCTAssertEqual(nonFiniteTip.rows.map(\.share), ["0%", "100%"])

        let short = ChartData(x: [1, 2], series: [
            ChartSeries(id: "a", name: "A", color: nil, darkColor: nil, values: [10]),
        ])
        let shortTip = try XCTUnwrap(ChartTooltip(data: short, type: .line, options: options(), visible: [true], zoomed: false, index: 1))
        XCTAssertEqual(shortTip.rows.map(\.value), ["0"])
        let shortCurrency = try XCTUnwrap(ChartTooltip(data: short, type: .bars, options: options(["currency": .string("TON")]), visible: [true], zoomed: false, index: 1))
        XCTAssertEqual(shortCurrency.rows.map(\.value), ["0"])
    }
}
