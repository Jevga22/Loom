import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class MagnifyRotateGestureTests: LoomUITestCase {
    func testDocumentsWithoutTheHandlersNeverResolveATarget() throws {
        let view = try loomView("""
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 80, height: 60).margin(leading: 100, top: 50).onTap { }
        }
        """, width: 400, height: 300, encoded: true)
        view.updateNow()
        XCTAssertFalse(view.runtime.pinchHandlers)
        XCTAssertFalse(view.gestureMagnify(at: CGPoint(x: 130, y: 70), phase: .began, magnification: 0.2))
        XCTAssertFalse(view.gestureRotate(at: CGPoint(x: 130, y: 70), phase: .began, degrees: 5))
        XCTAssertFalse(view.gestures.magnifyResolved)
        XCTAssertFalse(view.gestures.rotateResolved)
    }
}
