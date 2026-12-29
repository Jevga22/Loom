import XCTest
import LoomGeometry
@testable import LoomUI

final class HeadlessCapturePlanTests: XCTestCase {
    func testHeadlessCaptureDefaults() {
        XCTAssertEqual(LoomHeadlessCapturePlan.defaultScale, 2)
        XCTAssertEqual(LoomHeadlessCapturePlan.defaultFrame, CGRect(x: 0, y: 0, width: 1080, height: 800))
        XCTAssertEqual(LoomHeadlessCapturePlan.defaultBenchRate, 60)
        XCTAssertEqual(LoomHeadlessCapturePlan.headlessEnvKey, "LOOM_HEADLESS")
        XCTAssertTrue(LoomHeadlessCapturePlan.isHeadlessEnabled("1"))
        XCTAssertFalse(LoomHeadlessCapturePlan.isHeadlessEnabled("0"))
        XCTAssertFalse(LoomHeadlessCapturePlan.isHeadlessEnabled(nil))
    }

    func testPixelSizeAndCompositionFrame() {
        XCTAssertEqual(LoomHeadlessCapturePlan.pixelSize(for: CGSize(width: 100.4, height: 50.6), scale: 2), .init(width: 201, height: 101))
        XCTAssertEqual(LoomHeadlessCapturePlan.compositionFrame(windowSize: CGSize(width: 800, height: 500), boundsSize: CGSize(width: 800, height: 620)), CGRect(x: 0, y: 0, width: 800, height: 620))
        XCTAssertEqual(LoomHeadlessCapturePlan.compositionFrame(windowSize: CGSize(width: 800, height: 700), boundsSize: CGSize(width: 800, height: 620)), CGRect(x: 0, y: 0, width: 800, height: 700))
    }
}
