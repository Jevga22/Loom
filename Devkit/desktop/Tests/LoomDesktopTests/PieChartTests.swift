@testable import LoomDesktop
import LoomCompiler
import LoomCore
import XCTest

final class PieChartTests: XCTestCase {
    private let size = CGSize(width: 300, height: 200)
    private var picked: [String] = []

    private func open(_ extra: String = "") throws -> (screen: Screen, chart: Element) {
        let source = """
        state items = [["id": "a", "count": 50, "color": "#FF3B30", "badge": "Photos"], ["id": "b", "count": 30, "color": "#34C759"], ["id": "c", "count": 20, "color": "#007AFF"]]
        state total = "1.2 GB"
        on more() { items = [["id": "a", "count": 10, "color": "#FF3B30"], ["id": "b", "count": 30, "color": "#34C759"]]; total = "1.3 GB" }
        ZStack { PieChart(items, text: total).frame(width: 300, height: 200).onChange { emit("picked", newValue) }\(extra) }
        """
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
        screen.emitted = { [weak self] _, args in
            self?.picked.append(args.map(\.text).joined())
            return true
        }
        screen.frame(size, scale: 2, time: 0)
        return (screen, try XCTUnwrap(screen.runtime.root.firstPie))
    }

    private func settle(_ screen: Screen, from time: Double = 0, to end: Double = 4) {
        for step in 1...Int((end - time) * 60) { screen.frame(size, scale: 2, time: time + Double(step) / 60) }
    }

    private func point(_ chart: PieChart, _ index: Int) -> CGPoint {
        let angle = chart.sectors[index].middle
        return CGPoint(x: 150 + cos(angle) * 65, y: 100 + sin(angle) * 65)
    }

    func testSlicesCountUpFromTheirMean() throws {
        let (screen, element) = try open(), chart = PieChart.of(element)
        XCTAssertEqual(chart.sectors.count, 3)
        XCTAssertTrue(chart.sectors.allSatisfy { abs($0.count - 33) <= 1 })
        XCTAssertTrue(chart.isMoving(at: 0))
        settle(screen)
        XCTAssertEqual(chart.sectors.map(\.count), [50, 30, 20])
        XCTAssertEqual(chart.total, 100)
        XCTAssertFalse(chart.isMoving(at: 4))
        _ = screen.runtime.handle("more", [])
        screen.frame(size, scale: 2, time: 4)
        let counts = chart.sectors.map(\.count)
        XCTAssertEqual(counts[1], 30)
        XCTAssertTrue((11..<50).contains(counts[0]))
        XCTAssertNotNil(chart.roll)
        settle(screen, from: 4, to: 8)
        XCTAssertEqual(chart.sectors.map(\.count), [10, 30])
        XCTAssertNil(chart.roll)
    }

    func testHoverShrinksTheOtherSlicesAndShowsTheBadge() throws {
        let (screen, element) = try open(), chart = PieChart.of(element)
        settle(screen)
        screen.move(point(chart, 0), held: false)
        settle(screen, from: 4, to: 5)
        XCTAssertEqual(chart.hovered, "a")
        XCTAssertEqual(chart.sectors.map(\.radius), [91, 86, 86])
        XCTAssertEqual(chart.bubble?.badge, .string("Photos"))
        XCTAssertEqual(chart.fade.value(at: 5), 1)
        screen.move(point(chart, 1), held: false)
        settle(screen, from: 5, to: 6)
        XCTAssertEqual(chart.sectors.map(\.radius), [86, 91, 86])
        XCTAssertNil(chart.bubble)
        screen.move(CGPoint(x: 150, y: 100), held: false)
        settle(screen, from: 6, to: 7)
        XCTAssertNil(chart.hovered)
        XCTAssertEqual(chart.sectors.map(\.radius), [91, 91, 91])
    }

    func testSlicesThatGrowUnderAStillPointerTakeOverTheHover() throws {
        let (screen, element) = try open(), chart = PieChart.of(element)
        let angle = CGFloat.pi / 3 + 2 * .pi * 0.4
        screen.move(CGPoint(x: 150 + cos(angle) * 65, y: 100 + sin(angle) * 65), held: false)
        screen.frame(size, scale: 2, time: 0)
        XCTAssertEqual(chart.hovered, "b")
        settle(screen)
        XCTAssertEqual(chart.hovered, "a")
        XCTAssertEqual(chart.sectors.map(\.radius), [91, 86, 86])
        XCTAssertFalse(chart.isMoving(at: 4))
    }

    func testAClickPicksTheSliceAndHidesItsBadge() throws {
        let (screen, element) = try open(), chart = PieChart.of(element)
        settle(screen)
        let p = point(chart, 0)
        screen.move(p, held: false)
        settle(screen, from: 4, to: 5)
        screen.down(p, button: 0, clicks: 1, modifiers: 0)
        screen.up(p, button: 0, clicks: 1, modifiers: 0)
        settle(screen, from: 5, to: 6)
        XCTAssertEqual(picked, ["a"])
        XCTAssertNil(chart.bubble)
        screen.move(CGPoint(x: p.x + 1, y: p.y), held: false)
        settle(screen, from: 6, to: 7)
        XCTAssertNotNil(chart.bubble)
        let hole = CGPoint(x: 150, y: 100)
        screen.down(hole, button: 0, clicks: 1, modifiers: 0)
        screen.up(hole, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(picked, ["a"])
    }

    func testADisabledChartRunsOnlyItsTap() throws {
        let (screen, element) = try open(".disabled(true).onTap { emit(\"explain\", \"why\") }")
        settle(screen)
        let p = point(PieChart.of(element), 0)
        screen.down(p, button: 0, clicks: 1, modifiers: 0)
        screen.up(p, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(picked, ["why"])
    }

    func testShadeDarkensBothEdgesOfTheRing() {
        XCTAssertEqual(PieChartShade.shade(40), 1)
        XCTAssertEqual(PieChartShade.shade(75), 0)
        XCTAssertEqual(PieChartShade.shade(100), 1, accuracy: 1e-9)
        let bands = PieChartShade.bands(outer: 91)
        XCTAssertEqual(bands.first?.radius, 91)
        XCTAssertEqual(bands.map(\.radius), bands.map(\.radius).sorted(by: >))
        XCTAssertEqual(bands.last?.radius, 50)
        XCTAssertEqual(bands.last?.shade, 1)
        XCTAssertTrue(bands.contains { $0.shade == 0 })
    }

    func testParticlesStayInsideTheirSlice() {
        let sector = PieChartSector(index: 0, count: 1, start: .pi / 3, end: .pi, radius: 90)
        XCTAssertTrue(PieChartShade.holds(sector, angle: 2, distance: 60, reach: 4))
        XCTAssertFalse(PieChartShade.holds(sector, angle: 2, distance: 88, reach: 4))
        XCTAssertFalse(PieChartShade.holds(sector, angle: .pi / 3 + 0.01, distance: 60, reach: 4))
        XCTAssertFalse(PieChartShade.holds(sector, angle: 5, distance: 60, reach: 4))
        let wrapped = PieChartSector(index: 0, count: 1, start: 6, end: 7.2, radius: 90)
        XCTAssertTrue(PieChartShade.holds(wrapped, angle: 0.3, distance: 60, reach: 4))
    }
}

private extension Element {
    var firstPie: Element? { kind == .pieChart ? self : children.lazy.compactMap(\.firstPie).first }
}
