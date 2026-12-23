import LoomGame
import XCTest

final class NavGridStraightLineTests: XCTestCase {
    private func hall(doorway: Float) throws -> LoomNavGrid {
        let grid = try XCTUnwrap(LoomNavGrid(originX: -5, originZ: -5, sizeX: 10, sizeZ: 10, cell: 0.5))
        let width = 5 - doorway / 2
        let left = try XCTUnwrap(LoomNavShape(boxX: -5 + width / 2, z: 0, width: width, depth: 0.4))
        let right = try XCTUnwrap(LoomNavShape(boxX: 5 - width / 2, z: 0, width: width, depth: 0.4))
        grid.update(blocked: [left, right], open: [])
        return grid
    }

    func testClearLineThroughADoorwayBetweenCellCentresIsTaken() throws {
        let grid = try hall(doorway: 0.75)
        let path = try XCTUnwrap(grid.path(from: [0, -3], to: [0, 3], radius: 0.3))
        XCTAssertEqual(path.points, [[0, -3], [0, 3]])
        XCTAssertTrue(path.reached)
        XCTAssertTrue(grid.reachable(from: [0, -3], to: [0, 3], radius: 0.3))
        XCTAssertEqual(grid.path(from: [0, -3], to: [0, 3], radius: 0.4)?.reached, false)
        XCTAssertFalse(grid.reachable(from: [0, -3], to: [0, 3], radius: 0.4))
    }

    func testClearLineIsNotReplacedByADetour() throws {
        let grid = try XCTUnwrap(LoomNavGrid(originX: -5, originZ: -5, sizeX: 10, sizeZ: 10, cell: 0.5))
        let left = try XCTUnwrap(LoomNavShape(boxX: -1.875, z: 0, width: 3, depth: 0.4))
        let right = try XCTUnwrap(LoomNavShape(boxX: 1.875, z: 0, width: 3, depth: 0.4))
        grid.update(blocked: [left, right], open: [])
        XCTAssertEqual(grid.path(from: [0, -2], to: [0, 2], radius: 0.3)?.points, [[0, -2], [0, 2]])
        XCTAssertEqual(grid.path(from: [0, -2], to: [0, 9], radius: 0.3)?.points, [[0, -2], [0, 5]])
        XCTAssertEqual(grid.path(from: [0, -2], to: [0, 9], radius: 0.3)?.reached, false)
    }
}
