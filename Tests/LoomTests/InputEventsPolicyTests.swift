import XCTest
@testable import LoomCoreAnimation

final class InputEventsPolicyTests: XCTestCase {
    func testEventKindTableAndUnknownFallback() {
        XCTAssertEqual(LoomInputEventsPolicy.kindCode(rawValue: 1), 0)
        XCTAssertEqual(LoomInputEventsPolicy.kindCode(rawValue: 6), 1)
        XCTAssertEqual(LoomInputEventsPolicy.kindCode(rawValue: 22), 12)
        XCTAssertEqual(LoomInputEventsPolicy.kindCode(rawValue: 999), 20)
        XCTAssertEqual(Set(LoomInputEventsPolicy.eventTypes(for: [0, 12, 17])), [1, 22, 10])
    }

    func testRawScrollDeltaUsesCoreGraphicsValuesOrFallback() {
        XCTAssertEqual(LoomInputEventsPolicy.rawScrollDelta(axis2: 4, axis1: -5, count: 2, fallbackX: 1, fallbackY: 2).x, 4)
        XCTAssertEqual(LoomInputEventsPolicy.rawScrollDelta(axis2: 4, axis1: -5, count: 2, fallbackX: 1, fallbackY: 2).y, -5)
        XCTAssertEqual(LoomInputEventsPolicy.rawScrollDelta(axis2: nil, axis1: nil, count: nil, fallbackX: 1, fallbackY: 2).x, 1)
        XCTAssertEqual(LoomInputEventsPolicy.rawScrollDelta(axis2: nil, axis1: nil, count: nil, fallbackX: 1, fallbackY: 2).count, 0)
    }

    func testCaptureRestoreAndLossRules() {
        XCTAssertTrue(LoomInputEventsPolicy.restoresMouseMovedEvents(wasDisabled: true))
        XCTAssertFalse(LoomInputEventsPolicy.restoresMouseMovedEvents(wasDisabled: false))
        XCTAssertTrue(LoomInputEventsPolicy.losesCapture(windowResignedKey: true, sheetWillBegin: false, windowWillClose: false, windowMiniaturized: false, windowVisible: true, applicationResigned: false, applicationWillTerminate: false))
        XCTAssertTrue(LoomInputEventsPolicy.losesCapture(windowResignedKey: false, sheetWillBegin: false, windowWillClose: false, windowMiniaturized: false, windowVisible: false, applicationResigned: false, applicationWillTerminate: false))
        XCTAssertFalse(LoomInputEventsPolicy.losesCapture(windowResignedKey: false, sheetWillBegin: false, windowWillClose: false, windowMiniaturized: false, windowVisible: true, applicationResigned: false, applicationWillTerminate: false))
    }
}
