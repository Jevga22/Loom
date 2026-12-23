@testable import LoomDesktop
import LoomCompiler
import LoomCore
import XCTest

final class FrameSourceTests: XCTestCase {
    private let size = CGSize(width: 200, height: 100), point = CGPoint(x: 50, y: 50)

    private func open(_ source: String) throws -> Screen {
        let screen = try Screen(document: try LoomCompiler.compile(source), title: "", size: size, state: [:])
        screen.clock.uptime = { 0 }
        return screen
    }

    private func play(_ screen: Screen, _ times: [Double]) -> [Double?] {
        times.map { time in
            screen.frame(size, scale: 1, time: time)
            return screen.runtime.value(of: "ms")?.asDouble
        }
    }

    private func click(_ screen: Screen) {
        screen.down(point, button: 0, clicks: 1, modifiers: 0)
        screen.up(point, button: 0, clicks: 1, modifiers: 0)
    }

    func testFrameSourceFollowsTheFramesOfTheWindow() throws {
        let screen = try open("import time\nstate ms = 0 from time.frame()\nText(\"\\(ms)\")")
        XCTAssertEqual(play(screen, [0, 0.1, 0.2, 0.25]), [0, 100, 200, 250])
    }

    func testALongPauseCountsAsAQuarterOfASecond() throws {
        let screen = try open("import time\nstate ms = 0 from time.frame()\nText(\"\\(ms)\")")
        XCTAssertEqual(play(screen, [0, 0.1, 60, 60.1]), [0, 100, 350, 450])
    }

    func testFrameSourceKeepsItsOwnRate() throws {
        let screen = try open("import time\nstate ms = 0 from time.frame(10)\nText(\"\\(ms)\")")
        XCTAssertEqual(play(screen, [0, 0.05, 0.1, 0.15, 0.2]), [0, 0, 100, 100, 200])
    }

    func testFrameSourceWakesTheWindowOnlyWhileItRuns() throws {
        let screen = try open("""
        import time
        state on = true
        state ms = 0 from time.frame(0, 0, on)
        Text("\\(ms)").fillWidth().fillHeight().onTap { on = !on }
        """)
        XCTAssertEqual(play(screen, [0, 0.1]), [0, 100])
        XCTAssertNotNil(screen.clock.next)
        click(screen)
        XCTAssertEqual(play(screen, [0.2, 0.3]), [200, 200])
        XCTAssertNil(screen.clock.next)
        click(screen)
        XCTAssertEqual(play(screen, [5, 5.1]), [200, 300])
    }

    func testARunningFrameSourceDoesNotKeepAClosedScreen() throws {
        func playAndClose() throws -> () -> Screen? {
            let screen = try open("import time\nstate ms = 0 from time.frame()\nText(\"\\(ms)\")")
            XCTAssertEqual(play(screen, [0, 0.1]), [0, 100])
            return { [weak screen] in screen }
        }
        let closed = try playAndClose()
        XCTAssertNil(closed())
    }
}
