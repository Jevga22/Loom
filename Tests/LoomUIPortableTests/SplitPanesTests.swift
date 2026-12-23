import LoomCore
@testable import LoomUI
import XCTest

final class SplitPanesTests: XCTestCase {
    private func pane(_ width: CGFloat, max: CGFloat? = nil, fixed: Bool = false, collapsed: CGFloat? = nil) -> LoomSplitPaneSize {
        LoomSplitPaneSize(proportion: LoomSplitProportion(min: width, max: max ?? width), isFixed: fixed, collapsedWidth: collapsed)
    }

    private var content: LoomSplitPaneSize { pane(380, max: .greatestFiniteMagnitude) }

    private func columns(_ panes: [LoomSplitPaneSize?], width: CGFloat = 1000, collapsed: Bool = false, resizes: Bool = true, right: Bool = false,
                         railOnRight: Bool = false, insets: [Insets]? = nil, tokens: [String: Int] = [:]) throws -> LoomSplitColumns {
        let columns = LoomSplitColumns(LoomSplitPanes(panes: panes), insets: insets ?? panes.map { _ in Insets() }, size: CGSize(width: width, height: 600),
                                       collapsed: collapsed, resizes: resizes, sidebarOnRight: right, accessoryOnRight: railOnRight,
                                       planner: LoomSplitPanes.planner(tokens: tokens))
        return try XCTUnwrap(columns)
    }

    private func modes(triple: Bool = false) -> LoomSplitModes {
        var modes = LoomSplitModes()
        modes.set(LoomSplitProportion(min: 650, max: 1250), for: .dual)
        if triple { modes.set(LoomSplitProportion(min: 1250, max: .greatestFiniteMagnitude), for: .triple) }
        return modes
    }

    private func next(_ modes: LoomSplitModes, _ width: CGFloat, from state: LoomSplitState = .dual, canChange: Bool = true, collapses: Bool = false,
                      single: Bool = false) -> (state: LoomSplitState, collapsedByWidth: Bool?) {
        modes.next(width: width, state: state, canChange: canChange, collapses: collapses, single: single, planner: LoomSplitPanes.planner())
    }

    func testTheWidthChoosesHowManyPanesAreShown() {
        XCTAssertEqual(next(modes(triple: true), 1000).state, .dual)
        XCTAssertEqual(next(modes(triple: true), 1400).state, .triple)
        XCTAssertEqual(next(modes(), 1400).state, .dual, "a third pane needs its own proportion")
        XCTAssertEqual(next(modes(), 650).state, .dual)
        XCTAssertEqual(next(modes(), 649).state, .minimisize)
        XCTAssertEqual(next(modes(), 649, single: true).state, .single)
    }

    func testACollapseByWidthIsReportedOnceAndUndoneWithTheWidth() {
        XCTAssertEqual(next(modes(), 500).collapsedByWidth, true)
        XCTAssertNil(next(modes(), 500, from: .minimisize).collapsedByWidth)
        XCTAssertEqual(next(modes(), 1000, from: .minimisize).collapsedByWidth, false)
        XCTAssertEqual(next(modes(), 500, single: true).collapsedByWidth, false)
    }

    func testAForcedCollapseAndAFrozenSplitIgnoreTheWidth() {
        let forced = next(modes(), 1000, collapses: true)
        XCTAssertEqual(forced.state, .minimisize)
        XCTAssertNil(forced.collapsedByWidth)
        XCTAssertEqual(next(modes(), 400, from: .dual, canChange: false).state, .dual)
        XCTAssertEqual(next(LoomSplitModes(), 400, from: .single).state, .single, "without a proportion the state stays")
        var cleared = modes()
        cleared.set(LoomSplitProportion(min: 0, max: 0), for: .dual)
        XCTAssertEqual(next(cleared, 400).state, .dual)
    }

    func testFixedPanesKeepTheirWidthAndOnlyTheRailShrinks() {
        let panes = LoomSplitPanes(panes: [pane(90, fixed: true, collapsed: 56), pane(70, fixed: true), nil, pane(300), content])
        XCTAssertEqual(panes.fixedCount, 2)
        XCTAssertEqual(panes.fixedWidth(collapsed: false), 160)
        XCTAssertEqual(panes.fixedWidth(collapsed: true), 126)
        XCTAssertEqual(panes.accessoryWidth(collapsed: false), 90)
        XCTAssertEqual(panes.accessoryWidth(collapsed: true), 56)
        XCTAssertEqual(LoomSplitPanes(panes: [pane(70, fixed: true)]).accessoryWidth(collapsed: true), 0)
    }

    func testTheDividerBelongsToTheFirstPaneThatCanResize() {
        XCTAssertEqual(LoomSplitPanes(panes: [pane(70, fixed: true), nil, pane(300), content]).sidebar, 2)
        XCTAssertNil(LoomSplitPanes(panes: [pane(70, fixed: true), content]).sidebar, "the last pane takes what is left")
        XCTAssertNil(LoomSplitPanes(panes: []).sidebar)
    }

    func testTheLastPaneFillsTheSplitBehindTheOthers() throws {
        let layout = try columns([pane(70, fixed: true), pane(300), content], insets: [Insets(), Insets(), Insets(top: 10, bottom: 5)])
        XCTAssertEqual(layout.frames, [CGRect(x: 0, y: 0, width: 70, height: 600), CGRect(x: 70, y: 0, width: 300, height: 600),
                                       CGRect(x: 0, y: 10, width: 1000, height: 585)])
        XCTAssertEqual(layout.handle, CGRect(x: 365, y: 0, width: 10, height: 600))
        XCTAssertEqual(layout.leading, 370)
        XCTAssertEqual(layout.end, 1000)
        XCTAssertEqual(layout.available, 630)
        XCTAssertEqual(layout.occupied, 0)
    }

    func testASidebarOnTheRightTakesItsWidthFromTheEnd() throws {
        let layout = try columns([pane(300), content], right: true)
        XCTAssertEqual(layout.frames[0], CGRect(x: 700, y: 0, width: 300, height: 600))
        XCTAssertEqual(layout.handle.midX, 700)
        XCTAssertEqual(layout.leading, 0)
        XCTAssertEqual(layout.occupied, 300)
    }

    func testTheRailSitsBesideTheSidebarAndKeepsItsInsets() throws {
        let rail = pane(90, fixed: true, collapsed: 56), insets = [Insets(top: 8, leading: 8, bottom: 8), Insets(), Insets()]
        let wide = try columns([rail, pane(300), content], insets: insets)
        XCTAssertEqual(wide.frames[0], CGRect(x: 8, y: 8, width: 82, height: 584))
        XCTAssertEqual(wide.frames[1].minX, 90)
        let narrow = try columns([rail, pane(90), content], collapsed: true, insets: insets)
        XCTAssertEqual(narrow.frames[0], CGRect(x: 8, y: 8, width: 48, height: 584))
        XCTAssertEqual(narrow.leading, 146)
        let after = try columns([rail, pane(300), content], railOnRight: true, insets: insets)
        XCTAssertEqual(after.frames[0].minX, 308)
        XCTAssertEqual(after.frames[1].minX, 0)
    }

    func testASidebarLeavesRoomForTheContentUnlessItIsCollapsed() throws {
        XCTAssertEqual(try columns([pane(500), content], width: 700).frames[0].width, 350)
        XCTAssertEqual(try columns([pane(500), content], width: 700, tokens: ["splitContentMinimum": 420]).frames[0].width, 280)
        XCTAssertEqual(try columns([pane(90), content], width: 400, collapsed: true).frames[0].width, 90)
    }

    func testWithoutADividerThereIsNoHandleAndAGonePaneTakesNoRoom() throws {
        let layout = try columns([nil, pane(300), content], resizes: false)
        XCTAssertEqual(layout.handle, .zero)
        XCTAssertEqual(layout.frames.count, 3)
        XCTAssertEqual(layout.frames[1].minX, 0)
        XCTAssertEqual(layout.leading, 300)
    }
}
