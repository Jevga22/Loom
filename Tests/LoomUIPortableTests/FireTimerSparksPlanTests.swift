import XCTest
@testable import LoomUI

final class FireTimerSparksPlanTests: XCTestCase {
    func testOpacityAndDrawRules() {
        XCTAssertEqual(LoomFireTimerSparksPlan.opacity(at: 0.0, birth: 0.0, lifetime: 2.0), 1.0, accuracy: 0.0001)
        XCTAssertEqual(LoomFireTimerSparksPlan.opacity(at: 1.0, birth: 0.0, lifetime: 2.0), 0.25, accuracy: 0.0001)
        XCTAssertEqual(LoomFireTimerSparksPlan.opacity(at: 3.0, birth: 0.0, lifetime: 2.0), 0.0, accuracy: 0.0001)
        XCTAssertTrue(LoomFireTimerSparksPlan.shouldDraw(atStartupClamp: false, wasAtStartupClamp: true, isBlank: false))
        XCTAssertTrue(LoomFireTimerSparksPlan.shouldDraw(atStartupClamp: true, wasAtStartupClamp: false, isBlank: false))
        XCTAssertTrue(LoomFireTimerSparksPlan.shouldDraw(atStartupClamp: true, wasAtStartupClamp: true, isBlank: true))
        XCTAssertFalse(LoomFireTimerSparksPlan.shouldDraw(atStartupClamp: true, wasAtStartupClamp: true, isBlank: false))
        XCTAssertEqual(LoomFireTimerSparksPlan.particleOrigin(position: 10, radius: 2.5), 7.5, accuracy: 0.0001)
    }
}
