import CLoomHost
import PlatformServices
import XCTest
@testable import HostInput

final class HostCursorTests: XCTestCase {
    private final class Base: PlatformCursor {
        var calls: [String] = []
        func set(_ shape: PlatformCursorShape) { calls.append("set") }
        func push(_ shape: PlatformCursorShape) { calls.append("push") }
        func pop() { calls.append("pop") }
        func hide() { calls.append("hide") }
        func unhide() { calls.append("unhide") }
    }

    func testHidingComesFromTheCursorUnderneath() {
        let base = Base()
        let cursor = HostCursor(over: base)
        cursor.hide()
        cursor.unhide()
        XCTAssertEqual(base.calls, ["hide", "unhide"])
    }

    func testFrameEdgesUseTheResizeCursorOfTheirDirection() {
        XCTAssertEqual([.topLeft, .bottomRight].map { HostCursor.kind(.frameResize($0)) }, [UInt32(LOOM_CURSOR_RESIZE_NWSE), UInt32(LOOM_CURSOR_RESIZE_NWSE)])
        XCTAssertEqual([.topRight, .bottomLeft].map { HostCursor.kind(.frameResize($0)) }, [UInt32(LOOM_CURSOR_RESIZE_NESW), UInt32(LOOM_CURSOR_RESIZE_NESW)])
        XCTAssertEqual(HostCursor.kind(.frameResize(.left)), HostCursor.kind(.resizeLeftRight))
        XCTAssertEqual(HostCursor.kind(.frameResize(.top)), HostCursor.kind(.resizeUpDown))
    }
}
