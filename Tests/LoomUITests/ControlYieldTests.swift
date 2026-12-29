import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class ControlYieldTests: LoomUITestCase {
    func testAnElementCanDeclineKeyboardFocusForPressesOnIt() throws {
        let view = try hostedView("""
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 400, height: 300).onPress { }.takesFocus(false).id("surface")
            Rect().frame(width: 80, height: 60).margin(leading: 100, top: 50).onTap { }.id("control")
            Rect().frame(width: 80, height: 60).margin(leading: 250, top: 50).onPress { }.takesFocus(true).id("keeps")
        }
        """)
        XCTAssertTrue(view.runtime.declinesFocus)
        XCTAssertTrue(view.pointerDeclinesFocus(at: CGPoint(x: 20, y: 250)))
        XCTAssertFalse(view.pointerDeclinesFocus(at: CGPoint(x: 130, y: 70)))
        XCTAssertFalse(view.pointerDeclinesFocus(at: CGPoint(x: 280, y: 70)))
    }

    func testDocumentsWithoutTakesFocusPayNothing() throws {
        let view = try hostedView("Rect().frame(width: 400, height: 300).onDrag { }.yieldsToControls(false)")
        XCTAssertFalse(view.runtime.declinesFocus)
        XCTAssertFalse(view.pointerDeclinesFocus(at: CGPoint(x: 20, y: 250)))
    }
}
