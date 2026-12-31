import LoomCompiler
@testable import LoomCore
@_spi(LoomTools) @testable import LoomUI
import XCTest

final class StripWheelRouteTests: XCTestCase {
    private var wheel = LoomStripWheel<InputEventStub>()
    private var released: [InputEventStub] = []

    private func page(_ source: String, rightToLeft: Bool = false) throws -> Element {
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: LoomCompiler.compile(source), trust: .untrusted)), engine = LoomHostLayout(measurer: ZeroTextMeasurer())
        engine.rightToLeft = rightToLeft
        engine.placePage(runtime, in: CGSize(width: 200, height: 200))
        return runtime.root
    }

    private func strip(_ options: String = ", wheel: \"horizontal\"") throws -> Element {
        let root = try page("ScrollView(.horizontal\(options)) { for i in range(12) key i { Rect().frame(width: 90, height: 40) } }")
        var found: Element?
        root.forEachDescendant { if $0.kind == .hscroll { found = $0 } }
        let strip = try XCTUnwrap(found ?? (root.kind == .hscroll ? root : nil))
        strip.rendered = true
        return strip
    }

    private func send(_ event: InputEventStub, to strip: Element?) -> Element? {
        wheel.target(of: event, releasing: &released) { strip }
    }

    func testAPassingStripStartsAtItsRightEdgeInARightToLeftLayout() throws {
        let strip = try page("ScrollView(.horizontal, wheel: \"pass\") { for i in range(12) key i { Rect().frame(width: 90, height: 40) } }", rightToLeft: true)
        XCTAssertEqual(strip.scrollOffset.x, 880)
        XCTAssertEqual(strip.passingWheelDistance(-3), -3)
        XCTAssertNil(strip.passingWheelDistance(3))
    }

    func testAVerticalGestureGivesTheHeldEventsBackInOrder() throws {
        let strip = try strip()
        let first = InputEventStub(phase: .mayBegin), second = InputEventStub(phase: .began)
        XCTAssertTrue(send(first, to: strip) === strip)
        XCTAssertTrue(send(second, to: strip) === strip)
        XCTAssertNil(send(InputEventStub(dx: 3, dy: 3, phase: .changed), to: strip))
        XCTAssertTrue(released.count == 2 && released[0] === first && released[1] === second)
        XCTAssertTrue(wheel.buffered.isEmpty)
        XCTAssertNil(send(InputEventStub(dx: 30, phase: .changed), to: strip))
        XCTAssertNil(send(InputEventStub(dx: 30, momentum: .changed), to: strip))
        XCTAssertEqual(released.count, 2)
        XCTAssertTrue(send(InputEventStub(dx: 30, phase: .began), to: strip) === strip)
        XCTAssertTrue(released.isEmpty)
    }

    func testAStripThatIsGoneOrFitsItsAreaIsLeftAlone() throws {
        var strip: Element? = try strip()
        XCTAssertTrue(send(InputEventStub(dx: 9, phase: .began), to: strip) === strip)
        strip?.rendered = false
        XCTAssertNil(send(InputEventStub(dx: 9, phase: .changed), to: nil))
        strip?.rendered = true
        XCTAssertTrue(send(InputEventStub(dx: 9, phase: .changed), to: nil) === strip)
        strip?.contentSize.width = strip?.frame.width ?? 0
        XCTAssertNil(send(InputEventStub(dx: 9, phase: .changed), to: nil))
        weak var watched = strip
        strip = nil
        XCTAssertNil(watched)
        XCTAssertNil(send(InputEventStub(dx: 9, phase: .changed), to: nil))
    }
}
