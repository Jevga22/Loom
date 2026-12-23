@testable import LoomDesktop
import LoomCompiler
import LoomCore
import XCTest

final class WheelTests: XCTestCase {
    func testOnScrollReceivesWheelLinesRatherThanScaledPixels() throws {
        let document = try LoomCompiler.compile("""
        Rect().frame(width: 100, height: 100).onScroll { emit("wheel", dy, precise) }
        """)
        let size = CGSize(width: 100, height: 100), point = CGPoint(x: 50, y: 50)
        let screen = try Screen(document: document, title: "", size: size, state: [:])
        var events: [String] = []
        screen.emitted = { name, args in
            events.append(([name] + args.map(\.text)).joined(separator: " "))
            return true
        }
        screen.frame(size, scale: 1, time: 0)
        screen.scroll(point, dx: 0, dy: -120, precise: false)
        screen.scroll(point, dx: 0, dy: -20, precise: true)
        XCTAssertEqual(events, ["wheel -3 false", "wheel -20 true"])
    }

    func testOnScrollAndSwallowsScrollStopTheWheel() throws {
        let list = """
        ScrollView {
            VStack(spacing: 0) {
                Rect().frame(width: 100, height: 50).onScroll { emit("wheel") }
                Rect().frame(width: 100, height: 400)
            }
        }.frame(width: 100, height: 100)
        """
        func wheel(_ source: String, at y: CGFloat) throws -> (offset: CGFloat?, events: [String]) {
            let size = CGSize(width: 100, height: 100), point = CGPoint(x: 50, y: y)
            let screen = try Screen(document: try LoomCompiler.compile(source), title: "", size: size, state: [:])
            var events: [String] = []
            screen.emitted = { name, _ in
                events.append(name)
                return true
            }
            screen.frame(size, scale: 1, time: 0)
            screen.scroll(point, dx: 0, dy: -20, precise: true)
            return (screen.hit(point) { $0.kind == .scroll }?.element.scrollOffset.y, events)
        }

        let handled = try wheel(list, at: 25)
        XCTAssertEqual(handled.offset, 0)
        XCTAssertEqual(handled.events, ["wheel"])
        let passed = try wheel(list, at: 75)
        XCTAssertGreaterThan(try XCTUnwrap(passed.offset), 0)

        let covered = "ZStack { \(list)\nRect().frame(width: 100, height: 100).swallowsScroll() }"
        XCTAssertEqual(try wheel(covered, at: 75).offset, 0)

        let below = "ZStack { Rect().frame(width: 100, height: 100).onScroll { emit(\"wheel\") }.yieldsToControls()\n\(list) }"
        let yielded = try wheel(below, at: 75)
        XCTAssertGreaterThan(try XCTUnwrap(yielded.offset), 0)
        XCTAssertEqual(yielded.events, [])
    }
}
