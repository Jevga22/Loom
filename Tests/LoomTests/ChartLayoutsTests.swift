import Foundation
import LoomCore
import XCTest

final class ChartLayoutsTests: XCTestCase {
    private let data = ChartData(x: [0, 10, 20], series: [
        ChartSeries(id: "a", name: "A", color: nil, darkColor: nil, values: [1, 2, 3])
    ])

    func testPreviewSelectionAndMiniPlot() {
        let rect = ChartPreviewLayout.previewRect(in: CGRect(x: 0, y: 0, width: 232, height: 48))
        XCTAssertEqual(rect, CGRect(x: 16, y: 1, width: 200, height: 46))
        let glass = ChartPreviewLayout.selectionChrome(in: rect, range: 0.25...0.75, style: .glass)
        XCTAssertEqual(glass.frameRect, CGRect(x: 66, y: 1, width: 100, height: 46))
        XCTAssertEqual(glass.leftTintFrame.width, 60)
        XCTAssertEqual(glass.rightTintFrame.minX, 140)
        XCTAssertEqual(glass.leftHandleFrame, CGRect(x: -1, y: -1, width: 18, height: 48))
        let plain = ChartPreviewLayout.selectionChrome(in: rect, range: 0.25...0.75, style: .classic)
        XCTAssertEqual(plain.rightHandleFrame, CGRect(x: 89, y: 10, width: 12, height: 26))
        let pie = ChartPreviewLayout.miniPlotPlan(type: .pie, isPieZoomed: false, seriesCount: 3, visibleMask: [true, false])
        XCTAssertEqual(pie.type, .percent)
        XCTAssertEqual(pie.weights, [1, 0, 1])
        XCTAssertEqual(ChartPreviewLayout.miniPlotPlan(type: .pie, isPieZoomed: true, seriesCount: 1, visibleMask: []).type, .stackedBars)
        XCTAssertEqual(ChartPreviewLayout.miniPlotPlan(type: .bars, isPieZoomed: false, seriesCount: 1, visibleMask: []).type, .stackedBars)
    }

    func testSkeletonKeyAndLegend() {
        let key = ChartSkeletonLayout(size: CGSize(width: 320.1, height: 350), seriesCount: 2, isDark: false, animated: true)
        XCTAssertEqual(key, ChartSkeletonLayout(size: CGSize(width: 320, height: 350), seriesCount: 2, isDark: false, animated: true))
        var shapes: [(CGRect, CGFloat)] = []
        key.roundedRects(width: 320, measureTextWidth: { _ in 48 }) { shapes.append(($0, $1)) }
        XCTAssertEqual(shapes.count, 20)
        XCTAssertEqual(shapes[0].0, CGRect(x: 90, y: 14, width: 140, height: 14))
        XCTAssertEqual(shapes[16].0.maxY, 214, accuracy: 0.001)
        XCTAssertEqual(shapes[17].1, 9)
        XCTAssertEqual(shapes[18].0, CGRect(x: 16, y: 308, width: 88, height: 30))
    }

    func testHeaderPriorityAndButton() {
        var options = ChartOptions()
        options.title = "Sales"
        XCTAssertEqual(ChartHeaderLayout(options: options).title(data: data, range: 0...1, type: .pie, pieDay: 0), "Sales")
        options.title = ""
        let header = ChartHeaderLayout(options: options)
        XCTAssertEqual(header.title(data: data, range: 0...1, type: .pie, pieDay: 0), ChartMath.formatDayTitle(0))
        XCTAssertEqual(header.zoomLabel, "‹ Zoom Out")
        let frames = ChartHeaderLayout.zoomFrames(size: CGSize(width: 55, height: 13))
        XCTAssertEqual(frames.button, CGRect(x: 12, y: 7, width: 75, height: 26))
        XCTAssertEqual(frames.label.origin, CGPoint(x: 10, y: 6))
        XCTAssertEqual(ChartHeaderLayout.titleFrame(width: 200, size: frames.label.size).origin, CGPoint(x: 72, y: 12))
    }

    func testCartesianHover() throws {
        let rect = ChartHoverState.plotRect(in: CGRect(x: 0, y: 0, width: 132, height: 175), header: true)
        XCTAssertEqual(rect, CGRect(x: 16, y: 40, width: 100, height: 100))
        let line = try XCTUnwrap(ChartHoverState.cartesian(at: CGPoint(x: 120, y: 90), plotRect: rect, type: .line))
        XCTAssertFalse(line.redrawsBars)
        XCTAssertEqual(line.normalizedX, 1.04, accuracy: 0.001)
        XCTAssertEqual(line.index(data: data, range: 0...0.5, stepMidpointOffset: false, leadingInterval: 0), 1)
        let bars = try XCTUnwrap(ChartHoverState.cartesian(at: CGPoint(x: 66, y: 90), plotRect: rect, type: .stackedBars))
        XCTAssertTrue(bars.redrawsBars)
        XCTAssertNil(ChartHoverState.cartesian(at: CGPoint(x: 7, y: 90), plotRect: rect, type: .line))
        var options = ChartOptions()
        XCTAssertTrue(ChartHoverState.canHover(options: options, data: data))
        XCTAssertFalse(ChartHoverState.canHover(options: options, data: .empty))
        options.loading = true
        XCTAssertFalse(ChartHoverState.canHover(options: options, data: data))
        options.loading = false
        options.error = "Error"
        XCTAssertFalse(ChartHoverState.canHover(options: options, data: data))
    }
}
