#if DEBUG || os(Linux) || os(Windows)
import XCTest
@testable import LoomUI

private struct Offset: GPUIDrawnSpace {
    var x: CGFloat = 0
    var y: CGFloat = 0
    func rect(_ value: CGRect) -> CGRect { value.offsetBy(dx: x, dy: y) }
}

private final class Box: GPUIDrawnNode {
    var isHidden = false
    var opacity: Float = 1
    var masksToBounds = false
    var box: CGRect
    var frame: CGRect
    var isTransformed = false
    var castsShadow = false
    var picture: CGRect?
    var drawing: CGRect?
    var isStale = false
    var children: [Box]
    var drawsFreely: Bool { picture != nil || drawing != nil }

    init(_ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat, _ children: [Box] = []) {
        frame = CGRect(x: x, y: y, width: width, height: height)
        box = CGRect(x: 0, y: 0, width: width, height: height)
        self.children = children
    }

    func with(_ change: (Box) -> Void) -> Box {
        change(self)
        return self
    }
}

private final class Tree: GPUIDrawnTree {
    var read: [CGRect] = []
    func children(of node: Box) -> [Box] { node.children }
    func readIfStale(_ node: Box) {
        guard node.isStale else { return }
        node.isStale = false
        read.append(node.frame)
    }
    func pictureArea(of node: Box) -> CGRect? { node.picture }
    func drawingArea(of node: Box) -> CGRect? { node.drawing }
    func space(of child: Box, in parent: Box, _ space: Offset) -> Offset { Offset(x: space.x + child.frame.minX, y: space.y + child.frame.minY) }
}

final class GPUIReachTests: XCTestCase {
    private let tree = Tree()

    private func rect(_ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat) -> CGRect { CGRect(x: x, y: y, width: width, height: height) }

    func testAFrameHangsOnTheAnchor() {
        XCTAssertEqual(GPUIReach.frame(of: rect(5, 5, 40, 20), anchor: CGPoint(x: 0.5, y: 0), position: CGPoint(x: 100, y: 50)), rect(80, 50, 40, 20))
    }

    func testALayerThatMovesReachesEveryPlaceItVisits() {
        let bounds = rect(10, 20, 40, 20), anchor = CGPoint(x: 0.5, y: 0.5), position = CGPoint(x: 100, y: 100)
        XCTAssertEqual(GPUIReach.moving(bounds, of: bounds, anchor: anchor, position: position, scale: nil, positions: nil), rect(80, 90, 40, 20))
        XCTAssertEqual(GPUIReach.moving(bounds, of: bounds, anchor: anchor, position: position, scale: nil, positions: rect(0, 100, 50, 30)),
                       rect(-20, 90, 140, 50))
        XCTAssertEqual(GPUIReach.moving(rect(0, 20, 60, 20), of: bounds, anchor: anchor, position: position, scale: nil, positions: nil), rect(70, 90, 60, 20))
    }

    func testALayerThatTurnsOrGrowsReachesACircleAroundItsAnchor() {
        let bounds = rect(0, 0, 80, 60)
        XCTAssertEqual(GPUIReach.moving(bounds, of: bounds, anchor: CGPoint(x: 0.5, y: 0.5), position: .zero, scale: 1, positions: nil), rect(-50, -50, 100, 100))
        XCTAssertEqual(GPUIReach.moving(bounds, of: bounds, anchor: .zero, position: CGPoint(x: 10, y: 0), scale: 1.5, positions: rect(10, 0, 5, 0)),
                       rect(-140, -150, 305, 300))
        XCTAssertEqual(GPUIReach.moving(bounds, of: bounds, anchor: CGPoint(x: 1, y: 1), position: .zero, scale: 1, positions: nil), rect(-100, -100, 200, 200))
    }

    func testAShadowReachesItsBlurAroundTheMovedBox() {
        XCTAssertEqual(GPUIReach.shadow(of: rect(10, 10, 20, 20), x: 2, y: -4, reach: 6), rect(6, 0, 32, 32))
    }

    func testABoxWithEverythingInsideDoesNotOverflow() {
        XCTAssertFalse(tree.overflows(Box(0, 0, 100, 100, [Box(0, 0, 100, 100, [Box(10, 10, 80, 80)]), Box(-0.005, 0, 100, 100.005)])))
        XCTAssertTrue(tree.overflows(Box(0, 0, 100, 100, [Box(-0.02, 0, 50, 50)])))
        XCTAssertTrue(tree.overflows(Box(0, 0, 100, 100, [Box(10, 10, 50, 50, [Box(0, 0, 60, 10)])])))
    }

    func testWhatIsNotShownOrIsCutOffDoesNotOverflow() {
        let far = { Box(500, 0, 10, 10) }
        XCTAssertFalse(tree.overflows(Box(0, 0, 100, 100, [far().with { $0.isHidden = true }, far().with { $0.opacity = 0.001 }])))
        XCTAssertTrue(tree.overflows(Box(0, 0, 100, 100, [far().with { $0.opacity = 0.002 }])))
        XCTAssertFalse(tree.overflows(Box(0, 0, 100, 100, [Box(0, 0, 50, 50, [far()]).with { $0.masksToBounds = true }])))
        XCTAssertFalse(tree.overflows(Box(0, 0, 100, 100, [Box(500, 0, 0, 10)])))
        XCTAssertTrue(tree.overflows(Box(0, 0, 100, 100, [Box(500, 0, 0, 10, [Box(0, 0, 5, 5)])])))
    }

    func testFreeDrawingsTransformsAndShadowsOverflow() {
        XCTAssertTrue(tree.overflows(Box(0, 0, 100, 100).with { $0.picture = rect(0, 0, 1, 1) }))
        XCTAssertTrue(tree.overflows(Box(0, 0, 100, 100).with { $0.drawing = rect(0, 0, 1, 1) }))
        XCTAssertTrue(tree.overflows(Box(0, 0, 100, 100, [Box(10, 10, 10, 10).with { $0.isTransformed = true }])))
        XCTAssertTrue(tree.overflows(Box(0, 0, 100, 100, [Box(10, 10, 10, 10).with { $0.castsShadow = true }])))
        XCTAssertFalse(tree.overflows(Box(0, 0, 100, 100, [Box(10, 10, 10, 10).with { $0.castsShadow = true; $0.masksToBounds = true }])))
    }

    func testChildrenAreReadInOrderAndNotFurtherThanNeeded() {
        let stale = { (box: Box) in box.isStale = true }
        let root = Box(0, 0, 100, 100, [Box(1, 0, 10, 10).with(stale), Box(500, 0, 10, 10).with(stale), Box(2, 0, 10, 10).with(stale)])
        XCTAssertTrue(tree.overflows(root))
        XCTAssertEqual(tree.read.map(\.minX), [1, 500])
        _ = tree.outline(of: root, in: Offset())
        XCTAssertEqual(tree.read.map(\.minX), [1, 500, 2])
    }

    func testAnOutlineCoversPicturesDrawingsAndShownChildren() {
        let child = Box(90, 90, 20, 20, [Box(15, 0, 10, 10)])
        XCTAssertEqual(tree.outline(of: Box(0, 0, 100, 100, [child]), in: Offset(x: 5, y: 7)), rect(5, 7, 115, 110))
        let drawn = Box(0, 0, 100, 100).with { $0.picture = rect(-10, 0, 20, 20); $0.drawing = rect(0, 95, 10, 25) }
        XCTAssertEqual(tree.outline(of: drawn, in: Offset(x: 50, y: 30)), rect(40, 30, 110, 120))
        XCTAssertEqual(tree.outline(of: drawn.with { $0.masksToBounds = true }, in: Offset()), rect(0, 0, 100, 100))
        let hidden = [Box(500, 0, 10, 10).with { $0.isHidden = true }, Box(500, 0, 10, 10).with { $0.opacity = 0 }]
        XCTAssertEqual(tree.outline(of: Box(0, 0, 100, 100, hidden), in: Offset()), rect(0, 0, 100, 100))
        let cut = Box(50, 50, 100, 20, [Box(500, 0, 10, 10)]).with { $0.masksToBounds = true }
        XCTAssertEqual(tree.outline(of: Box(0, 0, 100, 100, [cut]), in: Offset()), rect(0, 0, 150, 100))
    }
}
#endif
