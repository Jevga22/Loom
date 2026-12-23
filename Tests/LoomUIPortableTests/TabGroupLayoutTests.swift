import XCTest
@testable import LoomUI

final class TabGroupLayoutTests: XCTestCase {
    private let layout = LoomTabGroupLayout(size: CGSize(width: 408, height: 48), count: 4, scale: 2)
    private let mirrored = LoomTabGroupLayout(size: CGSize(width: 408, height: 48), count: 4, scale: 2, rightToLeft: true)

    private func press(_ index: Int, held: CGFloat? = nil, in layout: LoomTabGroupLayout? = nil) -> LoomTabGroupGesture {
        let center = (layout ?? self.layout).itemFrames[index].midX
        return LoomTabGroupGesture(start: CGPoint(x: center, y: 20), center: center, sourceIndex: index, pressedAt: 10, heldPosition: held)
    }

    func testFramesFloorToPixelsAndMirror() {
        XCTAssertEqual(LoomTabGroupLayout(size: CGSize(width: 109, height: 40), count: 3, scale: 2).itemFrames,
                       [CGRect(x: 4, y: 4, width: 33.5, height: 32), CGRect(x: 37.5, y: 4, width: 33.5, height: 32), CGRect(x: 71, y: 4, width: 34, height: 32)])
        XCTAssertEqual(LoomTabGroupLayout(size: CGSize(width: 109, height: 40), count: 3, scale: 0).itemFrames[1], CGRect(x: 37, y: 4, width: 34, height: 32))
        XCTAssertEqual(mirrored.itemFrames[0], CGRect(x: 304, y: 4, width: 100, height: 40))
        XCTAssertTrue(LoomTabGroupLayout(size: .zero, count: 0, scale: 2).itemFrames.isEmpty)
    }

    func testPositionsClampAtTheEnds() {
        XCTAssertEqual(layout.position(at: -50), 0)
        XCTAssertEqual(layout.position(at: 104), 0.5)
        XCTAssertEqual(layout.position(at: 900), 3)
        XCTAssertEqual(mirrored.position(at: 304), 0.5)
        XCTAssertEqual(layout.selectionFrame(at: 0.5, lifted: true, nativeLens: true), CGRect(x: 44, y: -4, width: 120, height: 56))
        XCTAssertEqual(layout.selectionFrame(at: 9, lifted: false, nativeLens: false), layout.itemFrames[3])
    }

    func testQuickDragMovesTheSelection() {
        var gesture = press(0)
        XCTAssertNil(gesture.drag(to: CGPoint(x: 56.5, y: 90), timestamp: 11, layout: layout, canReorder: true))
        XCTAssertFalse(gesture.isDragging)
        XCTAssertEqual(gesture.drag(to: CGPoint(x: 114, y: 20), timestamp: 10.25, layout: layout, canReorder: true), .init(started: true, changed: true))
        XCTAssertFalse(gesture.reordersTabs)
        XCTAssertEqual(gesture.nearestIndex(count: 4), 1)
        XCTAssertEqual(gesture.nearestIndex(count: 1), 0)
        XCTAssertEqual(gesture.drag(to: CGPoint(x: 114, y: 25), timestamp: 12, layout: layout, canReorder: true), .init(started: false, changed: false))
        XCTAssertEqual(gesture.slot(of: 1), 1)
    }

    func testHeldDragReordersPastTheMiddleWithSlack() {
        for (layout, sign) in [(layout, CGFloat(1)), (mirrored, -1)] {
            var gesture = press(1, in: layout)
            func drag(_ distance: CGFloat) -> Int {
                _ = gesture.drag(to: CGPoint(x: gesture.start.x + distance * sign, y: 20), timestamp: 10.3, layout: layout, canReorder: true)
                return gesture.destination
            }
            XCTAssertEqual(drag(53), 1)
            XCTAssertTrue(gesture.reordersTabs)
            XCTAssertEqual(drag(55), 2)
            XCTAssertEqual(drag(47), 2)
            XCTAssertEqual(drag(45), 1)
        }
    }

    func testReorderOpensASlotAndFollowsTheSelection() {
        var gesture = press(0)
        _ = gesture.drag(to: CGPoint(x: 260, y: 20), timestamp: 11, layout: layout, canReorder: true)
        XCTAssertEqual(gesture.destination, 2)
        XCTAssertEqual((0 ..< 4).map(gesture.slot), [0, 0, 1, 3])
        XCTAssertEqual((0 ..< 4).map { gesture.indexAfterReorder(of: $0, count: 4) }, [2, 0, 1, 3])
        XCTAssertEqual(gesture.followedPosition(of: 0), gesture.position)
        XCTAssertNil(gesture.followedPosition(of: 2))
        var back = press(3)
        _ = back.drag(to: CGPoint(x: 150, y: 20), timestamp: 11, layout: layout, canReorder: true)
        XCTAssertEqual(back.destination, 1)
        XCTAssertEqual((0 ..< 4).map(back.slot), [0, 2, 3, 3])
        XCTAssertEqual((0 ..< 4).map { back.indexAfterReorder(of: $0, count: 4) }, [0, 2, 3, 1])
    }

    func testCaughtTabStaysWhereItWasUntilItReorders() {
        var gesture = press(1, held: 1.25)
        XCTAssertEqual(gesture.followedPosition(of: 1), 1.25)
        XCTAssertNil(gesture.followedPosition(of: 0))
        _ = gesture.drag(to: CGPoint(x: 204, y: 20), timestamp: 10.1, layout: layout, canReorder: true)
        XCTAssertEqual(gesture.followedPosition(of: 1), 1.25)
        XCTAssertEqual(press(1).followedPosition(of: 1), nil)
    }
}
