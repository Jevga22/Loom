@testable import LoomDesktop
import LoomCompiler
import XCTest

final class SegmentsTests: XCTestCase {
    private func picks(_ modifier: String = "", rightToLeft: Bool, at positions: [CGFloat]) throws -> [String] {
        let document = try LoomCompiler.compile("""
        Segments(titles: ["One", "Two", "Three"], selected: -1).fillWidth()\(modifier).onChange { emit("pick", newValue) }
        """)
        let size = CGSize(width: 306, height: 40)
        let screen = try Screen(document: document, title: "", size: size, state: [:], rightToLeft: rightToLeft)
        var picked = ""
        screen.emitted = { picked = $1.map(\.text).joined(); return true }
        screen.frame(size, scale: 1, time: 0)
        return positions.map { x in
            picked = "none"
            screen.down(CGPoint(x: x, y: 20), button: 0, clicks: 1, modifiers: 0)
            screen.up(CGPoint(x: x, y: 20), button: 0, clicks: 1, modifiers: 0)
            return picked
        }
    }

    func testMenuReportsTheSegmentUnderThePointerInBothDirections() throws {
        let document = try LoomCompiler.compile("""
        Segments(titles: ["All", "Missed", "Outgoing"], selected: 0).fillWidth().onMenu { emit("menu", segment) }
        """)
        let size = CGSize(width: 306, height: 40)
        for rtl in [false, true] {
            let screen = try Screen(document: document, title: "", size: size, state: [:], rightToLeft: rtl)
            var seen: [String] = []
            screen.emitted = { _, args in seen.append(args.first?.text ?? "missing"); return true }
            screen.frame(size, scale: 1, time: 0)
            for x in [1, 3, 103, 203, 303] {
                screen.down(CGPoint(x: x, y: 20), button: 1, clicks: 1, modifiers: 0)
            }
            XCTAssertEqual(seen, rtl ? ["-1", "2", "1", "0", "-1"] : ["-1", "0", "1", "2", "-1"])
        }
    }

    func testAValueOutsideTheTitlesSelectsNoSegment() throws {
        let document = try LoomCompiler.compile("""
        state tab = 0.0
        Segments(titles: ["One", "Two"], selected: tab).fillWidth()
        """)
        let size = CGSize(width: 306, height: 40)
        for (value, selected) in [(1, [false, true]), (-1, [false, false]), (2, [false, false]), (1e300, [false, false])] as [(Double, [Bool])] {
            let screen = try Screen(document: document, title: "", size: size, state: ["tab": .double(value)])
            screen.frame(size, scale: 1, time: 0)
            XCTAssertEqual(screen.accessNodes().map(\.on), selected, "\(value)")
        }
    }

    func testNonSegmentMenuPreservesCoordinatesAndReportsNoSegment() throws {
        let document = try LoomCompiler.compile("""
        Rect().frame(width: 40, height: 30).margin(leading: 20, top: 10).onMenu { emit("menu", x, y, rootX, rootY, segment) }
        """)
        let size = CGSize(width: 100, height: 60)
        let screen = try Screen(document: document, title: "", size: size, state: [:])
        var values: [String] = []
        screen.emitted = { _, args in values = args.map(\.text); return true }
        screen.frame(size, scale: 1, time: 0)
        screen.down(CGPoint(x: 25, y: 15), button: 1, clicks: 1, modifiers: 0)
        XCTAssertEqual(values, ["5", "5", "25", "15", "-1"])
    }

    func testLeftToRightSegmentsStartOnTheLeft() throws {
        XCTAssertEqual(try picks(rightToLeft: false, at: [1, 4, 102, 104, 202, 204, 302, 305]), ["0", "0", "0", "1", "1", "2", "2", "none"])
    }

    func testRightToLeftSegmentsStartOnTheRight() throws {
        XCTAssertEqual(try picks(rightToLeft: true, at: [305, 302, 204, 202, 104, 102, 4, 1]), ["0", "0", "0", "1", "1", "2", "2", "none"])
    }

    func testSegmentsKeptLeftToRightStartOnTheLeft() throws {
        XCTAssertEqual(try picks(".layoutDirection(.leftToRight)", rightToLeft: true, at: [1, 4, 102, 104, 202, 204, 302, 305]), ["0", "0", "0", "1", "1", "2", "2", "none"])
    }
}
