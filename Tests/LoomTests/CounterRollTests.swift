import LoomCore
import XCTest

final class CounterRollTests: XCTestCase {
    func testACountThatEndsInNULLeavesTheTextWhole() {
        XCTAssertEqual(LoomCounterText.segments("5 й", count: "й\0").map(\.text), ["5 й"])
        XCTAssertEqual(LoomCounterText.segments("5 й\0!", count: "й\0").map(\.text), ["5 ", "й", "\0", "!"])
    }

    func testACountInsideACharacterLeavesThatCharacterWhole() {
        XCTAssertEqual(LoomCounterText.segments("👨\u{200D}👩\u{200D}👧 👩", count: "👩").map(\.text), ["👨\u{200D}👩\u{200D}👧 ", "👩"])
        XCTAssertEqual(LoomCounterText.segments("a\r\nb", count: "\n").map(\.text), ["a\r\nb"])
    }
}
