import Foundation
import LoomCore
import XCTest

final class ChartZoomTests: XCTestCase {
    private let data = ChartData(x: (0..<10).map { Double($0) * 100 }, series: [
        ChartSeries(id: "a", name: "A", color: .token("red"), darkColor: .token("blue"), values: (0..<10).map { Double($0) }),
        ChartSeries(id: "b", name: "B", color: nil, darkColor: nil, values: (0..<10).map { Double($0) * 10 })
    ])
    private let button = CGRect(x: 12, y: 7, width: 75, height: 26)

    private func options(_ change: (inout ChartOptions) -> Void = { _ in }) -> ChartOptions {
        var options = ChartOptions()
        change(&options)
        return options
    }

    func testPieZoomKeepsTheWeekAroundThePoint() {
        let zoom = ChartPieZoom(around: 5, in: data)
        XCTAssertEqual(zoom.data.x, [200, 300, 400, 500, 600, 700, 800])
        XCTAssertEqual(zoom.data.series.map(\.id), ["a", "b"])
        XCTAssertEqual(zoom.data.series[0].color, .token("red"))
        XCTAssertEqual(zoom.data.series[0].darkColor, .token("blue"))
        XCTAssertEqual(zoom.data.series[1].values, [20, 30, 40, 50, 60, 70, 80])
        XCTAssertEqual(zoom.selectedIndex, 3)
    }

    func testPieZoomStaysInsideTheDataAtTheEnds() {
        let first = ChartPieZoom(around: 0, in: data)
        XCTAssertEqual(first.data.x.first, 0)
        XCTAssertEqual(first.data.count, 7)
        XCTAssertEqual(first.selectedIndex, 0)
        let last = ChartPieZoom(around: 9, in: data)
        XCTAssertEqual(last.data.x.first, 300)
        XCTAssertEqual(last.selectedIndex, 6)
        let short = ChartPieZoom(around: 1, in: ChartData(x: [1, 2, 3], series: []))
        XCTAssertEqual(short.data.x, [1, 2, 3])
        XCTAssertEqual(short.selectedIndex, 1)
    }

    func testMovingTheRangeSelectsAnotherDay() {
        var zoom = ChartPieZoom(around: 0, in: data)
        zoom.range = ChartMath.pagedRange(index: 4, count: zoom.data.count)
        XCTAssertEqual(zoom.selectedIndex, 4)
        XCTAssertEqual(zoom.data.x[zoom.selectedIndex], 400)
    }

    func testZoomOutButtonAcceptsClicksSixPointsAroundIt() {
        let zoomed = options { $0.zoomed = true }
        func click(_ x: CGFloat, _ y: CGFloat) -> ChartClick {
            ChartClick.onZoomOutButton(at: CGPoint(x: x, y: y), button: button, options: zoomed, showsPie: false)
        }
        XCTAssertEqual(click(6, 1), .zoomOut)
        XCTAssertEqual(click(92.5, 38.5), .zoomOut)
        XCTAssertEqual(click(5.5, 20), .none)
        XCTAssertEqual(click(93, 20), .none)
    }

    func testZoomOutButtonClosesThePieFirst() {
        let inside = CGPoint(x: 24, y: 20)
        XCTAssertEqual(ChartClick.onZoomOutButton(at: inside, button: button, options: options(), showsPie: true), .closePie)
        XCTAssertEqual(ChartClick.onZoomOutButton(at: inside, button: button, options: options { $0.zoomed = true }, showsPie: true), .closePie)
        XCTAssertEqual(ChartClick.onZoomOutButton(at: inside, button: button, options: options(), showsPie: false), .none)
    }

    func testPlotClickZoomsOnlyWhenTheChartAllowsIt() {
        let zoomable = options { $0.zoomable = true }
        XCTAssertEqual(ChartClick.onPlot(index: 4, data: data, type: .line, options: zoomable), .zoom(x: 400, index: 4))
        XCTAssertEqual(ChartClick.onPlot(index: 4, data: data, type: .line, options: options()), .none)
        XCTAssertEqual(ChartClick.onPlot(index: 4, data: data, type: .line, options: options { $0.zoomable = true; $0.zoomed = true }), .none)
        XCTAssertEqual(ChartClick.onPlot(index: nil, data: data, type: .line, options: zoomable), .none)
        XCTAssertEqual(ChartClick.onPlot(index: 10, data: data, type: .line, options: zoomable), .none)
    }

    func testPercentClickOpensThePieBeforeZooming() {
        let both = options { $0.zoomToPie = true; $0.zoomable = true }
        XCTAssertEqual(ChartClick.onPlot(index: 5, data: data, type: .percent, options: both), .openPie(ChartPieZoom(around: 5, in: data)))
        XCTAssertEqual(ChartClick.onPlot(index: 5, data: data, type: .stackedArea, options: both), .zoom(x: 500, index: 5))
        XCTAssertEqual(ChartClick.onPlot(index: 5, data: data, type: .percent, options: options { $0.zoomable = true }), .zoom(x: 500, index: 5))
    }

    func testPieSlicesAreNotDates() {
        XCTAssertEqual(ChartClick.onPlot(index: 1, data: data, type: .pie, options: options { $0.zoomable = true }), .none)
    }
}
