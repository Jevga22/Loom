import CLoomBridge
import Dispatch
import LoomBridge
@testable import LoomGame
import XCTest

final class LoomPathBridgeTests: XCTestCase {
    private func grid(_ side: Float = 32) throws -> LoomNavGrid {
        try XCTUnwrap(LoomNavGrid(originX: 0, originZ: 0, sizeX: side, sizeZ: side, cell: 0.5))
    }

    func testLongAndShortPathsOfOneFinderAreWhole() {
        let finder = LoomGridPathfinder()
        var path: [SIMD2<Int32>] = []
        for length in [2, 32, 33, 500, 1, 34, 501, 3] {
            let row = [UInt8](repeating: 0, count: length)
            XCTAssertTrue(finder.findPath(width: length, height: 1, blocked: row, from: [0, 0], to: [Int32(length) - 1, 0], into: &path))
            XCTAssertEqual(path, (0..<Int32(length)).map { [$0, 0] })
        }
    }

    func testTheCallersPathKeepsItsMemory() {
        var cells = [UInt8](repeating: 0, count: 128 * 128)
        for y in stride(from: 2, to: 126, by: 4) {
            for x in 0..<127 { cells[y * 128 + (y % 8 == 2 ? x : x + 1)] = 255 }
        }
        let finder = LoomGridPathfinder()
        var path: [SIMD2<Int32>] = []
        XCTAssertTrue(finder.findPath(width: 128, height: 128, blocked: cells, from: [0, 0], to: [127, 127], smooth: true, into: &path))
        let count = path.count, capacity = path.capacity
        XCTAssertGreaterThan(count, 30)
        for _ in 0..<100 {
            XCTAssertTrue(finder.findPath(width: 128, height: 128, blocked: cells, from: [0, 0], to: [127, 127], smooth: true, into: &path))
            XCTAssertEqual(path.count, count)
            XCTAssertEqual(path.capacity, capacity)
        }
        XCTAssertTrue(finder.findPath(width: 16, height: 16, blocked: [UInt8](repeating: 0, count: 256), from: [0, 0], to: [15, 15], into: &path))
        XCTAssertEqual(path.capacity, capacity)
    }

    func testRoutesOfOneTwoAndManyPointsAreWhole() throws {
        let grid = try grid()
        XCTAssertEqual(grid.path(from: [2, 2], to: [2, 2], radius: 0.4), LoomNavPath(points: [[2, 2]], reached: true))
        XCTAssertEqual(grid.path(from: [2, 2], to: [40, 2], radius: 0.4), LoomNavPath(points: [[2, 2], [32, 2]], reached: false))
        let walls = (0..<7).compactMap { LoomNavShape(boxX: $0 % 2 == 0 ? 14 : 18, z: Float($0) * 4 + 4, width: 28, depth: 0.5) }
        grid.update(blocked: walls, open: [])
        for _ in 0..<2 {
            let far = try XCTUnwrap(grid.path(from: [2, 2], to: [2, 30], radius: 0.4))
            XCTAssertGreaterThan(far.points.count, 14)
            XCTAssertEqual([far.points.first, far.points.last], [[2, 2], [2, 30]])
            XCTAssertEqual(Set(far.points).count, far.points.count)
            XCTAssertEqual(grid.path(from: [2, 2], to: [5, 2.5], radius: 0.4)?.points, [[2, 2], [5, 2.5]])
        }
    }

    func testAGridIsFreedWithItsSwiftObject() throws {
        weak var gone: LoomNavGrid?
        for _ in 0..<200 {
            let grid = try XCTUnwrap(LoomNavGrid(originX: 0, originZ: 0, sizeX: 1000, sizeZ: 1000, cell: 1))
            XCTAssertEqual(grid.update(blocked: [], open: []), 1_000_000)
            gone = grid
        }
        XCTAssertNil(gone)
        let last = loom_grid_path_new()
        XCTAssertTrue(loom_bridge_free(last.id))
        for id in last.id - 200 ..< last.id { XCTAssertEqual(loom_nav_grid_frame(id).state, LOOM_BRIDGE_FAILED) }
    }

    func testGridsOfManyThreadsStayApart() throws {
        let grids = try (0..<8).map { _ in try grid() }
        let expected = try (0..<8).map { index in try route(grid(), index) }
        DispatchQueue.concurrentPerform(iterations: 8) { index in
            for _ in 0..<20 { XCTAssertEqual(try? route(grids[index], index), expected[index]) }
        }
    }

    private func route(_ grid: LoomNavGrid, _ index: Int) throws -> LoomNavPath {
        let wall = try XCTUnwrap(LoomNavShape(boxX: 16, z: Float(index) + 4, width: 1, depth: 30))
        grid.update(blocked: [wall], open: [])
        return try XCTUnwrap(grid.path(from: [2, 4], to: [30, 4], radius: 0.4))
    }
}
