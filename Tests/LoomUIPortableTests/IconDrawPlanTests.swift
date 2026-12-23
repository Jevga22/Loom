import XCTest
import LoomGeometry
@testable import LoomUI

final class IconDrawPlanTests: XCTestCase {
    func testPaintModesAndGeometry() {
        XCTAssertEqual(LoomIconDrawPlan.defaultByteLimit, 16 << 20)
        XCTAssertEqual(LoomIconDrawPlan.defaultCountLimit, 4096)
        XCTAssertEqual(LoomIconDrawPlan.paintMode(isMask: false, hasFill: false), .direct)
        XCTAssertEqual(LoomIconDrawPlan.paintMode(isMask: true, hasFill: false), .direct)
        XCTAssertEqual(LoomIconDrawPlan.paintMode(isMask: true, hasFill: true), .mask)
        XCTAssertEqual(LoomIconDrawPlan.paintMode(isMask: false, hasFill: true), .tintedLayer)
        XCTAssertFalse(LoomIconDrawPlan.shouldDraw(rect: CGRect(x: 0, y: 0, width: 0, height: 10)))
        XCTAssertFalse(LoomIconDrawPlan.shouldDraw(rect: CGRect(x: 0, y: 0, width: 10, height: 0)))
        XCTAssertTrue(LoomIconDrawPlan.shouldDraw(rect: CGRect(x: 4, y: 6, width: 10, height: 12)))
        XCTAssertEqual(LoomIconDrawPlan.unflippedTranslateY(rect: CGRect(x: 4, y: 6, width: 10, height: 12)), 24)
        XCTAssertEqual(LoomIconDrawPlan.maskScale(pixelWidth: 48, pixelHeight: 32, size: CGSize(width: 24, height: 16)), CGPoint(x: 2, y: 2))
    }
}
