import Foundation
import LoomCore
import XCTest

final class ChartLegendInteractionTests: XCTestCase {
    private final class Display: ChartLegendDisplaying {
        var shakes: [Int] = []
        var redraws = 0

        func shakeChip(at index: Int) { shakes.append(index) }
        func renderLegend() { redraws += 1 }
    }

    private let series: Value = [["id": "b", "name": "Blue"], ["id": "a", "name": "Amber"], ["id": "c", "name": "Cherry"]]

    func testToggleSoloAndRestorePreserveSeriesOrderAndFeedback() {
        let state = ChartLegendState(), display = Display()
        state.configure(series: series, visible: .null, options: .null)
        XCTAssertNil(state.change(-1, solo: false, display: display))
        XCTAssertNil(state.change(3, solo: true, display: display))
        XCTAssertEqual(state.change(1, solo: false, display: display), ["b", "c"])
        XCTAssertEqual(state.change(1, solo: true, display: display), ["a"])
        XCTAssertNil(state.change(1, solo: false, display: display))
        XCTAssertEqual(display.shakes, [1])
        XCTAssertEqual(display.redraws, 2)
        XCTAssertEqual(state.change(1, solo: true, display: display), ["b", "a", "c"])
        XCTAssertEqual(display.redraws, 3)
    }

    func testMismatchedMasksCannotHideTheLastDisplayedSeries() {
        let state = ChartLegendState()
        state.configure(series: [["id": "only"]], visible: .null, options: .null)
        XCTAssertEqual(ChartVisibility.legendChange(index: 0, solo: false, series: state.series, mask: [true, true]), .invalidIndex)
        XCTAssertEqual(ChartVisibility.legendChange(index: 0, solo: true, series: state.series, mask: []), .invalidIndex)
    }

    func testSelectionFollowsExistingIDsButBindingTakesPrecedence() {
        let state = ChartLegendState(), display = Display()
        state.configure(series: series, visible: .null, options: .null)
        XCTAssertEqual(state.change(2, solo: true, display: display), ["c"])
        state.configure(series: series, visible: .null, options: .null)
        XCTAssertEqual(state.visibleMask, [false, false, true])
        state.configure(series: series, visible: ["a"], options: .null)
        XCTAssertEqual(state.visibleMask, [false, true, false])
        state.configure(series: [["id": "c"], ["id": "a"]], visible: .null, options: .null)
        XCTAssertEqual(state.visibleMask, [true, true])
        state.reset()
        XCTAssertTrue(state.series.isEmpty)
        XCTAssertTrue(state.visibleMask.isEmpty)
    }

    func testChipHitRespectsGapsWrappingAndEmptyLayouts() {
        let frames = ChartLegendLayout.frames(width: 132, titles: ["a", "b", "c"]) { _ in 5 }.frames
        XCTAssertEqual(frames.count, 3)
        XCTAssertEqual(ChartLegendLayout.hit(at: .init(x: frames[0].minX, y: frames[0].minY), frames: frames), 0)
        XCTAssertNil(ChartLegendLayout.hit(at: .init(x: frames[0].maxX + 1, y: frames[0].midY), frames: frames))
        XCTAssertEqual(ChartLegendLayout.hit(at: .init(x: frames[2].midX, y: frames[2].midY), frames: frames), 2)
        XCTAssertNil(ChartLegendLayout.hit(at: .zero, frames: []))
    }

    func testSizingKeepsFallbackAndCallsTheSuppliedTextMetrics() {
        var measured: [String] = []
        let size = ChartLegendState.measure(series: series, maxWidth: .infinity) { measured.append($0); return 20 }
        XCTAssertEqual(size, CGSize(width: 320, height: ChartLegendLayout.itemHeight))
        XCTAssertEqual(measured, ["Blue", "Amber", "Cherry"])
        XCTAssertNil(ChartLegendState.measureChart(options: .null, maxWidth: 200) { _ in 0 })
        XCTAssertEqual(ChartLegendState.measureChart(options: ["error": "failed"], maxWidth: .infinity) { _ in 0 }, CGSize(width: 320, height: 338))
    }
}
