@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class SegmentsTests: ScreenTestCase {
    override func setUpWithError() throws { prepareDesktopText() }

    private func open(_ source: String, _ size: CGSize = CGSize(width: 400, height: 60), rightToLeft: Bool = false, state: [String: Value] = [:]) throws -> (screen: Screen, segments: Element) {
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: state, rightToLeft: rightToLeft)
        screen.frame(size, scale: 1, time: 0)
        var found: Element?
        screen.runtime.root.forEachDescendant { if $0.kind == .segments { found = $0 } }
        return (screen, try XCTUnwrap(found))
    }

    private static let folders = "Segments(titles: [\"Personal\", \"Work and projects\", \"Channels\", \"Groups\", \"Unread messages\", \"Archive\"], binding: $folder).frame(width: 300)"

    func testASwipeThatTurnsThePageGoesOnOverTheTitles() throws {
        let size = CGSize(width: 300, height: 100)
        let (screen, segments) = try open("state folder = 0\nstate page = 0\nZStack { Pager(selection: $page) { Rect(); \(Self.folders) }.frame(width: 300, height: 100) }", size)
        for step in 1...8 {
            screen.scroll(CGPoint(x: 280, y: 50), dx: -20, dy: 0, precise: true)
            screen.frame(size, scale: 1, time: Double(step) / 60)
        }
        XCTAssertEqual(screen.segmentFrames(of: segments).first?.minX, 3)
        screen.frame(size, scale: 1, time: 5)
        XCTAssertEqual(screen.runtime.value(of: "page"), .int(1))
        XCTAssertTrue(screen.scrollsTitles(segments))
        let rest = screen.segmentFrames(of: segments)
        XCTAssertEqual(rest.first?.minX, 3)
        screen.scroll(CGPoint(x: 280, y: 50), dx: -20, dy: 0, precise: true)
        screen.frame(size, scale: 1, time: 5.1)
        XCTAssertEqual(screen.segmentFrames(of: segments), rest.map { $0.offsetBy(dx: -20, dy: 0) })
    }
}
