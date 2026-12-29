import Foundation
import LoomCore
import XCTest

final class SurfaceMenuInteractionTests: XCTestCase {
    func testSamplingACopyDoesNotAdvanceOrReconfigureTheLiveMenu() {
        let row = CGRect(x: 10, y: 10, width: 230, height: 42)
        var settings = LoomSurfaceMenuSettings()
        (settings.rowHeight, settings.rowInset) = (row.height, CGSize(width: row.minX, height: row.minY))
        var live = LoomSurfaceMenu(source: CGRect(x: 314, y: 278, width: 54, height: 54), destination: CGRect(x: 118, y: 278, width: 250, height: 230),
                                   destinationRadius: 32, rowCount: 5, settings: settings)
        live.open()
        var sample = live
        sample.advance(by: 0.4)
        XCTAssertFalse(live.isAtRest)
        XCTAssertNotEqual(sample.frame.morph.shape.size.width, live.frame.morph.shape.size.width)
        sample.dismiss()
        XCTAssertFalse(sample.isPresented)
        XCTAssertTrue(live.isPresented)
        XCTAssertEqual(live.time, 0)
        XCTAssertEqual(live.morph.settings.lensBlurRadius, 4)
        live.advance(by: 3)
        XCTAssertTrue(live.isAtRest)
        XCTAssertEqual(live.frame.morph.shape.radius, 32, accuracy: 0.01)
        sample.advance(by: 3)
        XCTAssertTrue(sample.isAtRest)
        XCTAssertEqual(sample.frame.morph.source.size.width, 54, accuracy: 0.01)
    }
}
