@testable import LoomDesktop
import LoomCompiler
import XCTest

final class PagerTests: XCTestCase {
    func testASwipeSettlesOnTheNearestPage() throws {
        let document = try LoomCompiler.compile("""
        state page = 0
        Pager(selection: $page) {
            Rect().onTap { emit("tap", 0) }
            Rect().onTap { emit("tap", 1) }
            Rect().onTap { emit("tap", 2) }
        }.frame(width: 200, height: 200)
            .onChange { emit("page", newValue) }
        """)
        let size = CGSize(width: 200, height: 200), point = CGPoint(x: 100, y: 100)
        let screen = try Screen(document: document, title: "", size: size, state: [:])
        var events: [String] = []
        screen.emitted = { name, args in
            events.append(([name] + args.map(\.text)).joined(separator: " "))
            return true
        }
        screen.frame(size, scale: 1, time: 0)
        screen.scroll(point, dx: -120, dy: 0, precise: true)
        screen.down(CGPoint(x: 150, y: 100), button: 0, clicks: 1, modifiers: 0)
        screen.up(CGPoint(x: 150, y: 100), button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(events, ["tap 1"])
        screen.frame(size, scale: 1, time: 5)
        XCTAssertEqual(events, ["tap 1", "page 1"])
    }

    func testAPageThatWasLeftIsNotDrawn() throws {
        let document = try LoomCompiler.compile("""
        state page = 0
        Pager(selection: $page) {
            VStack { Image("first").frame(width: 40, height: 40).offset(x: 170) }.fillWidth().fillHeight()
            VStack { Image("second").frame(width: 40, height: 40) }.fillWidth().fillHeight()
        }
        """)
        let size = CGSize(width: 200, height: 200), point = CGPoint(x: 100, y: 100)
        let screen = try Screen(document: document, title: "", size: size, state: [:])
        var drawn: [String] = []
        screen.draw { name, _, _ in
            drawn.append(name)
            return true
        }
        func pages(at time: Double) -> [String] {
            screen.frame(size, scale: 1, time: time)
            drawn = []
            screen.frame(size, scale: 1, time: time)
            return drawn
        }
        XCTAssertEqual(pages(at: 0), ["first"])
        screen.scroll(point, dx: -40, dy: 0, precise: true)
        XCTAssertEqual(pages(at: 0.1), ["first", "second"])
        XCTAssertEqual(pages(at: 5), ["first"])
        screen.show(["page": .int(1)])
        XCTAssertEqual(pages(at: 6), ["second"])
    }
}
