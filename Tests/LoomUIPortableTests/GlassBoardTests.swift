@testable import LoomUI
import XCTest

final class GlassBoardTests: XCTestCase {
    private final class Layer {
        let children: [Layer]
        init(_ children: [Layer] = []) { self.children = children }
    }

    private final class Glass: LoomGlassBoardMember {
        let name: String
        var dirty = false
        var isMounted = true
        var isBusy = false
        var key = true
        init(_ name: String) { self.name = name }

        private(set) var unmounts = 0
        func unmount() { unmounts += 1 }

        func follow(keyWindow: Bool) -> Bool {
            defer { key = keyWindow }
            return key != keyWindow
        }
    }

    private typealias Board = LoomGlassBoard<Glass, Glass>

    private func draw(_ board: Board, root: Layer, _ drawn: inout [String], changes: Set<String> = []) -> Int {
        var names: [String] = []
        let count = board.draw(board.ordered(from: root) { $0.children }, group: {
            names.append($0.name)
            return changes.contains($0.name)
        }, commit: { names.append("commit") }, control: {
            names.append($0.name)
            return changes.contains($0.name)
        })
        drawn = names
        return count
    }

    func testGlassIsDrawnInPaintOrderAndControlsComeLast() {
        let front = Layer(), inner = Layer(), back = Layer([inner])
        let root = Layer([back, front])
        let board = Board()
        board.register(control: Glass("control"), owner: root)
        for (name, owner) in [("front", front), ("inner", inner), ("back", back)] { board.register(Glass(name), owner: owner) }
        var names: [String] = []
        XCTAssertEqual(draw(board, root: root, &names, changes: ["inner", "control"]), 2)
        XCTAssertEqual(names, ["back", "inner", "front", "commit", "control"])
    }

    func testGlassOutsideTheTreeIsDrawnAfterTheRest() {
        let shown = Layer(), away = Layer()
        let board = Board()
        board.register(Glass("away"), owner: away)
        board.register(Glass("shown"), owner: shown)
        XCTAssertEqual(board.ordered(from: Layer([shown])) { $0.children }.map(\.group.name), ["shown", "away"])
    }

    func testUnmountedGlassLeavesTheBoard() {
        let root = Layer(), other = Layer()
        let board = Board(), gone = Glass("gone"), control = Glass("control")
        gone.isMounted = false
        gone.isBusy = true
        control.isMounted = false
        board.register(gone, owner: root)
        board.register(control: control, owner: other)
        var names: [String] = []
        XCTAssertEqual(draw(board, root: root, &names, changes: ["gone", "control"]), 0)
        XCTAssertEqual(names, ["commit"])
        XCTAssertTrue(board.isEmpty)
        XCTAssertFalse(board.busy)
        XCTAssertEqual([gone.unmounts, control.unmounts], [1, 1])
    }

    func testTheBoardIsBusyWhileSomethingOnItMoves() {
        let root = Layer(), other = Layer()
        let board = Board(), glass = Glass("glass"), control = Glass("control")
        board.register(glass, owner: root)
        board.register(control: control, owner: other)
        var names: [String] = []
        for moving in [glass, control] {
            moving.isBusy = true
            _ = draw(board, root: root, &names)
            XCTAssertTrue(board.busy)
            moving.isBusy = false
        }
        _ = draw(board, root: root, &names)
        XCTAssertFalse(board.busy)
    }

    func testOnlyGlassWithAnotherKeyStateBecomesDirty() {
        let board = Board(), active = Glass("active"), inactive = Glass("inactive"), control = Glass("control")
        inactive.key = false
        let owners = [Layer(), Layer(), Layer()]
        board.register(active, owner: owners[0])
        board.register(inactive, owner: owners[1])
        board.register(control: control, owner: owners[2])
        board.follow(keyWindow: false)
        XCTAssertTrue(active.dirty)
        XCTAssertFalse(inactive.dirty)
        XCTAssertTrue(control.dirty)
    }

    func testOnePassIsScheduledAtATimeAndTimesAreKeptApart() {
        let board = Board()
        XCTAssertTrue(board.schedule())
        XCTAssertFalse(board.schedule())
        board.startScheduled()
        XCTAssertTrue(board.schedule())
        board.record(drawn: 0, seconds: 2)
        board.record(drawn: 3, seconds: 5)
        XCTAssertEqual(board.passes, 1)
        XCTAssertEqual(board.lastHashSeconds, 2)
        XCTAssertEqual(board.lastPassSeconds, 5)
    }
}
