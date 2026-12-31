#if LOOM_PORTABLE
import Foundation
import LoomCompiler
@testable import LoomCore
import LoomGeometry
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class PortableListMembersTests: HeldMotionTestCase {

    private func feed(_ count: Int = 60, at offset: CGFloat, prepare: (LoomView) -> Void = { _ in }) throws -> (view: LoomView, list: Element) {
        let view = try view("""
        state rows = range(0, \(count))
        state tall = -1
        ScrollView { List(spacing: 0) { for row in rows key row { Rect().frame(width: 50, height: row == tall ? 50 : 20).id("row" + str(row)) } } }.frame(height: 100).id("list")
        """)
        prepare(view)
        let list = try XCTUnwrap(view.element(id: "list"))
        view.scroll(list, toOffset: offset, animated: false)
        drawFrame(view)
        return (view, list)
    }

    private func change(_ view: LoomView, _ name: String, _ value: Value) { view.runtime.set(name, value) }

    private func built(_ view: LoomView) -> [Int] {
        let rows = view.runtime.lazyForEaches[0].lazyRows ?? []
        return rows.indices.filter { rows[$0] != nil }
    }

    func testRowsStandAtOnceWhenTheHostAsksForNoAnimation() throws {
        let row = "Rect().frame(width: 50, height: row == 0 ? space : 20)"
        let view = try view("meta structuralAnimation = 0.2\nstate space = 0\nScrollView { List { for row in range(0, 10) key row { \(row) } } }.frame(height: 100)")
        var curves = 0
        for (duration, space, slides) in [(nil, 5, 1), (0.2, 10, 2), (0, 20, 2)] as [(Double?, Int, Int)] {
            view.structuralAnimation = duration ?? view.structuralAnimation
            change(view, "space", .int(space))
            view.updateNow()
            if view.surface.session.moveCurve != nil { curves += 1 }
            XCTAssertEqual(curves, slides, "\(String(describing: duration))")
        }
    }

    func testEveryMemberStartsAsOnTheMac() throws {
        let view = try view("Rect()")
        XCTAssertEqual(view.lazyViewportPadding, 0.25)
        XCTAssertEqual(view.lazyKeep, 4)
        XCTAssertEqual(view.renderMargins.create, 200)
        XCTAssertEqual(view.renderMargins.keep, 520)
        XCTAssertTrue(view.prewarmsListText)
        XCTAssertTrue(view.shapesOffMain)
        XCTAssertTrue(view.coalescesListScrollUpdates)
        XCTAssertFalse(view.rigidListRows)
        XCTAssertFalse(view.fadesOffscreenListMoves)
        XCTAssertNil(view.listMoveBackdrop)
        XCTAssertEqual(view.fractionalLayerFrameIDs, [])
    }

    func testMembersKeepWhatTheyAreGivenWithinTheLimitsOfTheMac() throws {
        let view = try view("Rect()")
        for (given, kept) in [(CGFloat(1), CGFloat(0.25)), (-1, 0), (.nan, 0.25), (.infinity, 0.25), (0.1, 0.1)] {
            view.lazyViewportPadding = given
            XCTAssertEqual(view.lazyViewportPadding, kept)
        }
        view.renderMargins = (300, 100)
        XCTAssertEqual(view.renderMargins.create, 300)
        XCTAssertEqual(view.renderMargins.keep, 300)
        view.renderMargins = (0, 140)
        XCTAssertEqual(view.renderMargins.keep, 140)
        view.lazyKeep = 10
        view.prewarmsListText = false
        view.shapesOffMain = false
        view.coalescesListScrollUpdates = false
        view.rigidListRows = true
        view.fadesOffscreenListMoves = true
        view.listMoveBackdrop = "card"
        view.fractionalLayerFrameIDs = ["-card"]
        XCTAssertEqual(view.lazyKeep, 10)
        XCTAssertFalse(view.prewarmsListText)
        XCTAssertFalse(view.shapesOffMain)
        XCTAssertFalse(view.coalescesListScrollUpdates)
        XCTAssertTrue(view.rigidListRows)
        XCTAssertTrue(view.fadesOffscreenListMoves)
        XCTAssertEqual(view.listMoveBackdrop, "card")
        XCTAssertEqual(view.fractionalLayerFrameIDs, ["-card"])
    }

    func testAnotherDocumentKeepsTheMembers() throws {
        let view = try view("Rect()")
        view.lazyKeep = 2
        view.rigidListRows = true
        view.listMoveBackdrop = "card"
        view.update(context: LoomUIContext(theme: .dark, localize: { $0 }), document: try LoomCompiler.compile("Rect().id(\"other\")"))
        XCTAssertEqual(view.surface.session.hostRules.rowKeep, 2)
        XCTAssertTrue(view.surface.session.hostRules.rigidRows)
        XCTAssertEqual(view.surface.session.hostRules.moveBackdrop, "card")
    }

    func testAnAnimatedScrollGoesOnThroughAKeptOffset() throws {
        let kept = try feed(at: 210)
        var finished: Bool?
        kept.view.scroll(kept.list, toOffset: 410, animated: true, duration: 1, timing: .named("linear")) { finished = $0 }
        drawFrame(kept.view, after: 0.5)
        XCTAssertEqual(kept.list.scrollOffset.y, 310, accuracy: 0.5)
        change(kept.view, "rows", numbers([100, 101, 102] + Array(0..<60)))
        kept.view.updateNow(preservingScrollOffsetOf: kept.list)
        XCTAssertEqual(kept.list.scrollOffset.y, 310, accuracy: 0.5)
        drawFrame(kept.view, after: 0.5)
        XCTAssertEqual(kept.list.scrollOffset.y, 410)
        XCTAssertEqual(finished, true)
    }

    func testRowsAreKeptAsFarAsLazyKeepSays() throws {
        for (keep, first) in [(CGFloat(10), 199), (4, 229), (1, 244), (0.25, 247)] {
            let page = try feed(1000, at: 0) { $0.lazyKeep = keep }
            for offset in stride(from: CGFloat(100), through: 5000, by: 100) {
                page.view.scroll(page.list, toOffset: offset, animated: false)
                page.view.updateNow()
            }
            XCTAssertEqual(built(page.view).first, first, "\(keep)")
        }
    }
}
#endif
