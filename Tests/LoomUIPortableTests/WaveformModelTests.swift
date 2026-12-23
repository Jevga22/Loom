import XCTest
import LoomCore
@testable import LoomUI

final class WaveformModelTests: XCTestCase {
    func testMetricsClampValuesAndReadBottomAlignment() {
        let metrics = WaveformMetrics(.record([
            "width": .double(0.2),
            "gap": .double(-1),
            "min": .double(-2),
            "max": .double(7),
            "radius": .double(3),
            "alignment": .string("bottom")
        ]))
        XCTAssertEqual(metrics.bar, 0.5)
        XCTAssertEqual(metrics.gap, 0)
        XCTAssertEqual(metrics.minHeight, 0)
        XCTAssertEqual(metrics.maxHeight, 7)
        XCTAssertEqual(metrics.radius, 3)
        XCTAssertTrue(metrics.alignsToBottom)
        XCTAssertEqual(WaveformMetrics(.string("invalid")), WaveformMetrics())
    }

    func testTrimAndPlayedWidthMatchHostRules() {
        XCTAssertEqual(WaveformProgress.trim(min: 2, max: 8), 2..<8)
        XCTAssertEqual(WaveformProgress.trim(min: 0, max: 0), 0..<CGFloat.greatestFiniteMagnitude)
        XCTAssertEqual(WaveformProgress.trim(min: 4, max: 4), 4..<4)
        XCTAssertEqual(WaveformProgress.trim(min: .nan, max: 8), 0..<8)
        XCTAssertEqual(WaveformProgress.trim(min: -.infinity, max: .infinity), 0..<CGFloat.greatestFiniteMagnitude)
        XCTAssertEqual(WaveformProgress.trim(min: 4, max: .nan), 4..<4)
        XCTAssertEqual(WaveformProgress.playedWidth(progress: 7, trim: 2..<8), 5)
        XCTAssertEqual(WaveformProgress.playedWidth(progress: 1, trim: 2..<8), 0)
        XCTAssertEqual(WaveformProgress.playedWidth(progress: 20, trim: 2..<8), 6)
    }

    func testBarsFollowWidthMetricsAndTrim() {
        var metrics = WaveformMetrics()
        metrics.bar = 4
        metrics.gap = 2
        metrics.minHeight = 2
        metrics.maxHeight = 10
        metrics.radius = 5
        let bars = WaveformBars.layout(peaks: [0, 0.5, 1], metrics: metrics, height: 20, width: 15, trim: 5..<10)
        XCTAssertEqual(bars.count, 2)
        XCTAssertEqual(bars[0].rect, CGRect(x: 0, y: 9, width: 4, height: 2))
        XCTAssertEqual(bars[0].radius, 1)
        XCTAssertFalse(bars[0].inside)
        XCTAssertEqual(bars[1].rect, CGRect(x: 6, y: 7.5, width: 4, height: 5))
        XCTAssertEqual(bars[1].radius, 2)
        XCTAssertTrue(bars[1].inside)
    }

    func testBottomAlignedBarsAndWidthLimits() {
        var metrics = WaveformMetrics()
        metrics.bar = 2
        metrics.gap = 1
        metrics.minHeight = 1
        metrics.maxHeight = 8
        metrics.alignsToBottom = true
        let bars = WaveformBars.layout(peaks: [1, 0.5, 0.5], metrics: metrics, height: 10, width: 6, trim: 0..<100)
        XCTAssertEqual(bars.count, 2)
        XCTAssertEqual(bars[0].rect, CGRect(x: 0, y: 2, width: 2, height: 8))
        XCTAssertEqual(bars[1].rect, CGRect(x: 3, y: 6, width: 2, height: 4))
        XCTAssertTrue(WaveformBars.layout(peaks: [1], metrics: metrics, height: 10, width: 0, trim: 0..<100).isEmpty)
    }
}
