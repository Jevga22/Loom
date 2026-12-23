import XCTest
@testable import LoomUI

final class ChartHeaderZoomPolicyTests: XCTestCase {
    func testHeaderRenderActions() {
        XCTAssertEqual(ChartHeaderZoomPolicy.headerRenderAction(header: false, titleLaidOut: false), .hideAndClearDeferred)
        XCTAssertEqual(ChartHeaderZoomPolicy.headerRenderAction(header: false, titleLaidOut: true), .hideAndClearDeferred)
        XCTAssertEqual(ChartHeaderZoomPolicy.headerRenderAction(header: true, titleLaidOut: false), .scheduleDeferred)
        XCTAssertEqual(ChartHeaderZoomPolicy.headerRenderAction(header: true, titleLaidOut: true), .renderImmediate)
    }

    func testDeferredTitleGating() {
        XCTAssertTrue(ChartHeaderZoomPolicy.canRunDeferredTitle(error: "", loading: false))
        XCTAssertFalse(ChartHeaderZoomPolicy.canRunDeferredTitle(error: "failed", loading: false))
        XCTAssertFalse(ChartHeaderZoomPolicy.canRunDeferredTitle(error: "", loading: true))
    }

    func testZoomOutPolicy() {
        let glass = ChartHeaderZoomPolicy.zoomOut(isEffectivelyZoomed: true, glass: true, buttonHeight: 26)
        XCTAssertTrue(glass.visible)
        XCTAssertFalse(glass.resetFrame)
        XCTAssertTrue(glass.glass)
        XCTAssertEqual(glass.textRole, .text)
        XCTAssertEqual(glass.cornerRadius, 13)
        let classic = ChartHeaderZoomPolicy.zoomOut(isEffectivelyZoomed: true, glass: false, buttonHeight: 26)
        XCTAssertEqual(classic.textRole, .accent)
        XCTAssertFalse(classic.glass)
        let hidden = ChartHeaderZoomPolicy.zoomOut(isEffectivelyZoomed: false, glass: true, buttonHeight: 26)
        XCTAssertFalse(hidden.visible)
        XCTAssertTrue(hidden.resetFrame)
        XCTAssertEqual(ChartHeaderZoomPolicy.zoomOutCornerRadius(buttonHeight: 26), 13)
    }
}
