import XCTest
import LoomCore
@testable import LoomUI

final class ChartPreviewStateTests: XCTestCase {
    func testVisibilityOverrideResetsOnlyWhenSeriesIDsChange() {
        var state = ChartPreviewState()
        func configure(_ ids: [String], value: Double, type: ChartType, visible: Value = .null) {
            let series = ids.map { ChartSeries(id: $0, name: $0, color: nil, darkColor: nil, values: [value]) }
            _ = state.configure(data: ChartData(x: [0], series: series), type: type, options: ChartOptions(), range: .null, visible: visible)
        }
        let ids = ["a", "b"]
        configure(ids, value: 1, type: .line)
        state.applyInteractiveVisible(["a"])
        state.beginPieZoom(data: state.data, range: 0...0.5)
        configure(ids, value: 2, type: .line)
        XCTAssertFalse(state.isPieZoomed)
        XCTAssertEqual(state.visibleMask, [true, false])
        configure(ids, value: 2, type: .bars, visible: .list([.string("b")]))
        XCTAssertEqual(state.visibleMask, [false, true])
        configure(ids, value: 2, type: .bars)
        XCTAssertEqual(state.visibleMask, [true, false])
        configure(["b", "a"], value: 2, type: .bars)
        XCTAssertEqual(state.visibleMask, [true, true])
    }

    func testPieRangeAndWidthKey() {
        var state = ChartPreviewState()
        state.setInteractiveRange(0.1...0.4)
        state.beginPieZoom(data: .empty, range: 0...0.5)
        XCTAssertTrue(state.isPaged)
        state.setInteractiveRange(0.5...1)
        XCTAssertFalse(state.updateRange(.list([.double(0.2), .double(0.8)])))
        XCTAssertEqual(state.range, 0.5...1)
        state.endPieZoom()
        XCTAssertEqual(state.range, 0.2...0.8)
        let key = ChartTextWidthKey(text: "A", size: 12.25, weightRaw: ChartFontWeightCode.bold.rawValue)
        XCTAssertEqual(key.sizeTenths, 123)
        XCTAssertEqual(key.weightRaw, 3)
    }
}
