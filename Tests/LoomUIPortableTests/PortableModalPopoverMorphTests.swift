#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
import LoomCoreAnimation
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class PortableModalPopoverMorphTests: HeldMotionTestCase {
    override var motionSteps: Int { 20 }

    private let window = LoomPresentedWindow(size: CGSize(width: 320, height: 240))
    private var root: LoomHostView { window.root }
    private var savedMorphReduceMotion = LoomModalMorph.reduceMotion

    override func setUp() {
        super.setUp()
        savedMorphReduceMotion = LoomModalMorph.reduceMotion
        LoomModalMorph.reduceMotion = { false }
        LoomModalMorphContext.clear()
        LoomPortableInput.shared.isActive = true
        window.isKeyWindow = true
    }

    override func tearDown() {
        for view in root.subviews { view.removeFromSuperview() }
        LoomModalMorph.reduceMotion = savedMorphReduceMotion
        LoomModalMorphContext.clear()
        pass(2)
        super.tearDown()
    }

    private func page(_ source: String = "Rect().fill(.background)", frame: CGRect = CGRect(x: 0, y: 0, width: 320, height: 240)) throws -> LoomView {
        LoomView(document: try LoomCompiler.compile(source), frame: frame, trust: .app)
    }

    private func host(_ view: LoomView) {
        view.autoresizingMask = [.width, .height]
        view.frame = root.bounds
        root.addSubview(view)
        view.updateNow()
    }

    func testPopoverLocationFollowsItsElementAndEndsWithItOrItsWindow() throws {
        let source = try page("""
        state shown = true
        state y = 200
        ZStack(alignment: .topLeading) {
            if shown { Rect().fill(.accent).frame(width: 20, height: 20).offset(x: 10, y: y).id("target") }
        }.background(.accent).fillWidth().fillHeight()
        """)
        host(source)
        XCTAssertNil(source.popoverLocation("missing"))
        let held = try XCTUnwrap(source.popoverLocation("target"))
        XCTAssertEqual(held(), CGRect(x: 10, y: 200, width: 20, height: 20))
        source.runtime.set("y", .int(10))
        source.updateNow()
        XCTAssertEqual(held(), CGRect(x: 10, y: 10, width: 20, height: 20))
        source.isHidden = true
        XCTAssertNil(held())
        source.isHidden = false
        XCTAssertNotNil(held())
        source.runtime.set("shown", .bool(false))
        source.updateNow()
        XCTAssertNil(held())
        source.runtime.set("shown", .bool(true))
        source.updateNow()
        XCTAssertNil(held())
        let again = try XCTUnwrap(source.popoverLocation("target"))
        XCTAssertNotNil(again())
        source.removeFromSuperview()
        root.addSubview(source)
        XCTAssertNil(again())
    }

    func testPopoverLocationFollowsSingleStepWindowResizes() throws {
        for width in [160, 600] as [CGFloat] {
            let source = try page("""
            HStack { Spacer(); Rect().frame(width: 40, height: 20).id("target") }.fillWidth()
            """)
            window.setFrame(CGRect(x: 0, y: 0, width: 320, height: 240), display: true)
            host(source)
            let held = try XCTUnwrap(source.popoverLocation("target"))
            window.setFrame(CGRect(x: 0, y: 0, width: width, height: 240), display: true)
            RunLoop.current.run(until: Date().addingTimeInterval(0.05))
            XCTAssertEqual(held()?.maxX, width)
            source.removeFromSuperview()
        }
    }
}
#endif
