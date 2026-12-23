import LoomCore
@testable import LoomUI
import XCTest

final class ChartPreviewDragTests: XCTestCase {
    private let area = CGRect(x: 16, y: 1, width: 200, height: 40)

    private func preview() -> ChartPreviewState {
        var state = ChartPreviewState()
        let series = ["0", "1"].map { ChartSeries(id: $0, name: "", color: nil, darkColor: nil, values: [1, 5]) }
        _ = state.configure(data: ChartData(x: [0, 1], series: series), type: .line, options: ChartOptions(), range: .null, visible: .null)
        return state
    }

    func testADragMovesTheRangeUntilItEnds() throws {
        var state = preview()
        state.setInteractiveRange(0.2...0.6)
        XCTAssertNil(state.continueDrag(to: 100, in: area), "no drag has begun")
        XCTAssertNil(state.beginDrag(at: 96, in: area, clicks: 1))
        let moved = try XCTUnwrap(state.continueDrag(to: 116, in: area))
        XCTAssertEqual(moved.lowerBound, 0.3, accuracy: 1e-9)
        XCTAssertEqual(state.range, moved)
        state.endDrag()
        XCTAssertNil(state.continueDrag(to: 156, in: area))
        XCTAssertEqual(state.range, moved)
    }

    func testNewDataStopsTheDragAndADoubleClickShowsEverything() {
        var state = preview()
        state.setInteractiveRange(0.2...0.6)
        XCTAssertNil(state.beginDrag(at: 96, in: area, clicks: 1))
        let series = [ChartSeries(id: "0", name: "", color: nil, darkColor: nil, values: [4])]
        XCTAssertTrue(state.configure(data: ChartData(x: [0], series: series), type: .line, options: ChartOptions(), range: .null, visible: .null))
        XCTAssertNil(state.continueDrag(to: 116, in: area))
        state.setInteractiveRange(0.2...0.6)
        XCTAssertEqual(state.beginDrag(at: 96, in: area, clicks: 2), 0...1)
        XCTAssertEqual(state.range, 0...1)
        XCTAssertNil(state.continueDrag(to: 116, in: area))
    }

    func testPagesAndCursorsFollowThePieDay() {
        var state = preview()
        XCTAssertNil(state.selectAdjacentPage(1))
        state.setInteractiveRange(0.4...0.9)
        XCTAssertEqual(state.cursor(at: CGPoint(x: 96, y: 10), in: area), "resizeLeftRight")
        XCTAssertNil(state.cursor(at: CGPoint(x: 96, y: 60), in: area))
        state.beginPieZoom(data: state.data, range: 0...0.5)
        XCTAssertEqual(state.selectAdjacentPage(1), 0.5...1)
        XCTAssertNil(state.selectAdjacentPage(1))
        XCTAssertEqual(state.cursor(at: CGPoint(x: 196, y: 10), in: area), "openHand")
        XCTAssertEqual(state.cursor(at: CGPoint(x: 40, y: 10), in: area), "pointingHand")
    }
}
