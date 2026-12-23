import LoomCore
import XCTest
@testable import LoomUI

final class PieChartSectionTests: XCTestCase {
    private final class Picture {}
    private typealias State = PieChartSectionState<String, Picture>

    private func sector(_ start: CGFloat = 1, _ end: CGFloat = 2, radius: CGFloat = 90, index: Int = 0, count: Int = 3) -> PieChartSector {
        PieChartSector(index: index, count: count, start: start, end: end, radius: radius)
    }

    private func outline(_ sector: PieChartSector, color: String = "red", stroke: String = "white", scale: CGFloat = 2) -> State.Outline {
        .init(sector: sector, inner: 40, strokeWidth: 1, color: color, stroke: stroke, scale: scale)
    }

    func testTheRingGoesOutAndComesBackOnTheInnerCircle() {
        let layout = PieChartLayout(size: CGSize(width: 200, height: 200), strokeWidth: 1)
        let ring = layout.ring(sector())
        XCTAssertEqual(ring, [PieChartArc(center: layout.center, radius: 90, start: 1, end: 2), PieChartArc(center: layout.center, radius: 40, start: 2, end: 1)])
        XCTAssertEqual(ring.map(\.reversed), [false, true])
        XCTAssertEqual(layout.wedge(sector()), ring[0])
    }

    func testOnlyWhatIsSeenRedrawsTheOutline() {
        var state = State()
        XCTAssertEqual(state.redraw(outline(sector()), force: false), .outline)
        XCTAssertEqual(state.redraw(outline(sector()), force: false), .nothing)
        XCTAssertEqual(state.redraw(outline(sector()), force: true), .contents)
        XCTAssertEqual(state.redraw(outline(sector(index: 4, count: 9)), force: false), .nothing, "the place and the count of an item are not part of the outline")
        for next in [outline(sector(1, 3)), outline(sector(1, 3, radius: 80)), outline(sector(1, 3, radius: 80), color: "blue"),
                     outline(sector(1, 3, radius: 80), color: "blue", stroke: "black"), outline(sector(1, 3, radius: 80), color: "blue", stroke: "black", scale: 1)] {
            XCTAssertEqual(state.redraw(next, force: false), .outline)
            XCTAssertEqual(state.outline, next)
        }
    }

    func testColoursAndLabelsAreMadeOncePerChange() {
        var state = State()
        XCTAssertTrue(state.recolors("red"))
        XCTAssertFalse(state.recolors("red"))
        XCTAssertTrue(state.recolors("blue"))
        let label = State.Label(text: "29%", fontSize: 12, color: "white", scale: 2)
        XCTAssertTrue(state.redrawsLabel(label))
        XCTAssertFalse(state.redrawsLabel(label))
        XCTAssertTrue(state.redrawsLabel(.init(text: "30%", fontSize: 12, color: "white", scale: 2)))
        XCTAssertEqual(state.label?.text, "30%")
    }

    func testParticlesFollowThePictureAndItsScale() {
        var state = State()
        let a = Picture(), b = Picture()
        XCTAssertEqual(state.showParticles(nil, scale: 2), .keep)
        XCTAssertEqual(state.showParticles(a, scale: 2), .show)
        XCTAssertEqual(state.showParticles(a, scale: 2), .keep)
        XCTAssertEqual(state.showParticles(a, scale: 1), .show)
        XCTAssertEqual(state.showParticles(b, scale: 1), .show)
        XCTAssertEqual(state.showParticles(nil, scale: 1), .remove)
        XCTAssertEqual(state.showParticles(nil, scale: 3), .keep)
        XCTAssertEqual(state.showParticles(b, scale: 3), .show)
    }
}
