import XCTest
@testable import LoomUI

final class MenuPointHostPolicyTests: XCTestCase {
    func testAutomationMenuShortCircuitAndPressSelection() {
        var targetChecks = 0
        func checkTarget() -> Bool {
            targetChecks += 1
            return true
        }
        XCTAssertFalse(LoomMenuPointHostPolicy.canOpenAutomationMenu(isVisible: false, hasTarget: checkTarget()))
        XCTAssertEqual(targetChecks, 0)
        XCTAssertTrue(LoomMenuPointHostPolicy.canOpenAutomationMenu(isVisible: true, hasTarget: checkTarget()))
        XCTAssertEqual(targetChecks, 1)
        XCTAssertTrue(LoomMenuPointHostPolicy.selectsOpeningPressEvent(onPress: true))
        XCTAssertFalse(LoomMenuPointHostPolicy.selectsOpeningPressEvent(onPress: false))
    }
}
