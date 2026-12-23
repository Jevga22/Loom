import Foundation
@testable import LoomUI
import XCTest

final class SectionPagesModelTests: XCTestCase {
    private let size = CGSize(width: 400, height: 300)

    private func pages(_ count: Int, selected: Int = 0) -> SectionPages {
        var pages = SectionPages(count: count, selected: selected)
        pages.attach(pages.selected, parked: false)
        return pages
    }

    private func x(_ pages: SectionPages, _ index: Int, rightToLeft: Bool = false) -> CGFloat {
        pages.frame(of: index, size: size, rightToLeft: rightToLeft).minX
    }

    func testTheSelectionIsKeptInsideThePages() {
        XCTAssertEqual(SectionPages(count: 3, selected: 9).selected, 2)
        XCTAssertEqual(SectionPages(count: 3, selected: -1).selected, 0)
        XCTAssertEqual(SectionPages(count: 0, selected: 4).count, 1)
    }

    func testPagesWaitOneWidthAwayHoweverFarTheyAre() {
        let model = pages(5, selected: 2)
        XCTAssertEqual((0..<5).map { x(model, $0) }, [-400, -400, 0, 400, 400])
        XCTAssertEqual((0..<5).map { x(model, $0, rightToLeft: true) }, [400, 400, 0, -400, -400])
    }

    func testANeighbourIsParkedBeforeTheSwipeShowsIt() {
        var model = pages(3, selected: 1)
        XCTAssertEqual(model.track(-30, width: 400), 2)
        model.attach(2, parked: true)
        XCTAssertEqual(model.placement(of: 2), .parked)
        XCTAssertEqual(model.order, [2, 1])
        XCTAssertNil(model.track(-60, width: 400))
        XCTAssertEqual(model.placement(of: 2), .page)
        XCTAssertEqual(x(model, 1), -90)
        XCTAssertEqual(x(model, 2), 310)
        XCTAssertEqual(x(model, 2, rightToLeft: true), -310)
        XCTAssertEqual(model.position(width: 400), 1.225, accuracy: 0.0001)
        XCTAssertEqual(model.target(width: 400, velocity: 0), 1)
        XCTAssertNil(model.track(-150, width: 400))
        XCTAssertEqual(model.target(width: 400, velocity: 0), 2)
    }

    func testTheFirstAndLastPagesHaveNothingBeyondThem() {
        var first = pages(2)
        XCTAssertNil(first.neighbor(towards: 5))
        XCTAssertEqual(first.neighbor(towards: -5), 1)
        XCTAssertNil(first.track(80, width: 400))
        XCTAssertEqual(x(first, 0), 0)
        XCTAssertNil(pages(2, selected: 1).neighbor(towards: -5))
    }

    func testSettlingMakesTheOldGenerationStaleAndLeavesTheOtherPagesToDetach() {
        var model = pages(4)
        model.attach(1, parked: true)
        let old = model.beginSettle()
        XCTAssertEqual(model.placement(of: 1), .page)
        XCTAssertTrue(model.select(1))
        XCTAssertFalse(model.select(1))
        XCTAssertEqual(model.others, [0])
        XCTAssertNotEqual(old, model.beginSettle())
        model.detach(0)
        XCTAssertEqual(model.order, [1])
        XCTAssertEqual(model.placement(of: 0), .detached)
    }

    func testCatchingASettleKeepsThePageWhereItIsShown() {
        var model = pages(5, selected: 3)
        for index in [0, 2] { model.attach(index, parked: false) }
        model.catchSettle(at: 120, rightToLeft: false)
        XCTAssertEqual(x(model, 3), 120)
        XCTAssertEqual(model.distant, [0])
        model.catchSettle(at: 120, rightToLeft: true)
        XCTAssertEqual(x(model, 3, rightToLeft: true), 120)
        model.catchSettle(at: nil, rightToLeft: false)
        XCTAssertEqual(x(model, 3), -120)
        model.center()
        XCTAssertEqual(x(model, 3), 0)
    }

    func testReplacedContentGetsItsOwnSlot() {
        var model = pages(2)
        let old = model.slot(0)
        XCTAssertEqual(model.index(ofSlot: old), 0)
        model.replaceContent(at: 0)
        XCTAssertNil(model.index(ofSlot: old))
        XCTAssertEqual(model.index(ofSlot: model.slot(0)), 0)
        XCTAssertNil(model.index(ofSlot: model.slot(1)), "a detached page has no slot")
    }

    func testRestartingForgetsThePagesButNotTheGeneration() {
        var model = pages(3, selected: 2)
        model.interrupt()
        let generation = model.generation
        model.restart(count: 2, selected: 7)
        XCTAssertEqual(model.selected, 1)
        XCTAssertEqual(model.order, [])
        XCTAssertEqual(model.generation, generation)
    }

    func testANewPageMountsUnderTheNextMountedOne() {
        let mounts = SectionPages.mounts([false, false, true, false, true, false])
        XCTAssertEqual(mounts.map(\.page), [0, 1, 3])
        XCTAssertEqual(mounts.map(\.above), [2, 2, 4])
    }
}
