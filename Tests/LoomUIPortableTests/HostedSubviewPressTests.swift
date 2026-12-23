import LoomGeometry
@testable import LoomUI
import XCTest

final class HostedSubviewPressTests: XCTestCase {
    private let regions = [
        LoomHostedSubviewPressRegion(rect: CGRect(x: 0, y: 0, width: 100, height: 50), scale: 1.03),
        LoomHostedSubviewPressRegion(rect: CGRect(x: 0, y: 60, width: 100, height: 50), scale: 0.9),
    ]

    func testAPressFollowsThePointerInItsOwnRegion() {
        var model = LoomHostedSubviewPressModel()
        XCTAssertEqual(model.begin(at: CGPoint(x: 10, y: 10), in: regions).map(\.pressed), [true])
        XCTAssertNil(model.move(to: CGPoint(x: 20, y: 20)))
        XCTAssertEqual(model.move(to: CGPoint(x: 20, y: 70))?.pressed, false)
        XCTAssertNil(model.move(to: CGPoint(x: 20, y: 80)))
        XCTAssertEqual(model.move(to: CGPoint(x: 20, y: 40))?.pressed, true)
        XCTAssertEqual(model.end()?.region.scale, 1.03)
        XCTAssertFalse(model.isTracking)
        XCTAssertNil(model.end())
    }

    func testANewPressReleasesTheRegionThatWasStillHeld() {
        var model = LoomHostedSubviewPressModel()
        _ = model.begin(at: CGPoint(x: 10, y: 10), in: regions)
        let changes = model.begin(at: CGPoint(x: 10, y: 70), in: regions)
        XCTAssertEqual(changes.map(\.pressed), [false, true])
        XCTAssertEqual(changes.map(\.region.scale), [1.03, 0.9])
        XCTAssertEqual(model.begin(at: CGPoint(x: 10, y: 200), in: regions).map(\.pressed), [false])
        XCTAssertFalse(model.isTracking)
    }

    func testTheTransformScalesAroundTheRegionCenter() {
        let t = regions[1].transform(center: CGPoint(x: 50, y: 85), anchor: CGPoint(x: 30, y: 65))
        XCTAssertEqual(t.m11, 0.9, accuracy: 1e-9)
        XCTAssertEqual(t.m22, 0.9, accuracy: 1e-9)
        XCTAssertEqual(t.m33, 1, accuracy: 1e-9)
        XCTAssertEqual(t.m41, 2, accuracy: 1e-9)
        XCTAssertEqual(t.m42, 2, accuracy: 1e-9)
    }
}
