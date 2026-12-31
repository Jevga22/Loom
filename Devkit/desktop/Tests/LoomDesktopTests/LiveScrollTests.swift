@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class LiveScrollTests: ScreenTestCase {
    private let point = CGPoint(x: 100, y: 100)
    private var now = 0.0

    private func open(_ height: Int = 1000) throws -> Screen {
        let screen = try make("""
        import scroll
        on liveScroll(phase, y, id, t) { emit("live", phase, y, id == nil ? "none" : id, t) }
        on jump() { scroll.toOffset("feed", 300, false) }
        ScrollView { Rect().frame(width: 200, height: \(height)) }.fillWidth().fillHeight().id("feed")
        """)
        now = 0
        screen.clock.uptime = { [unowned self] in self.now }
        screen.hear { _, arguments in self.events.append(arguments.map(\.text).joined(separator: " ")) }
        frame(screen, at: 0)
        return screen
    }

    private func frame(_ screen: Screen, at time: Double) {
        now = time
        screen.frame(size, scale: 1, time: time)
    }

    func testARollingWheelMovesTheListForTheAppInEveryFrame() throws {
        hold(Screen.rollsWheel, true) { Screen.rollsWheel = $0 }
        let screen = try open()
        screen.scroll(point, dx: 0, dy: -120, precise: false)
        var places: [CGFloat] = []
        for step in 1...60 {
            frame(screen, at: Double(step) / 60)
            _ = screen.rollWheel()
            let list = try XCTUnwrap(screen.runtime.root.firstScrollDescendant)
            XCTAssertEqual(list.scrollOffset.y, screen.hostedPage?.scrollOffsets(of: list)?.shown.y)
            places.append(list.scrollOffset.y)
        }
        XCTAssertGreaterThan(Set(places).count, 5)
        XCTAssertEqual(places.last, 120)
    }
}
