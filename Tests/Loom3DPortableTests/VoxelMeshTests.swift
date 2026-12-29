import XCTest
import LoomSIMD
@testable import Loom3D
import LoomCore

final class VoxelMeshTests: XCTestCase {
    func testAQuadIsSplitAlongTheAskedDiagonal() {
        let corners = (0..<4).map { Vertex3D(F3(Float($0), 0, 0), F3(0, 1, 0), UInt32($0)) }
        var mesh = MeshData()
        for flip in [false, true] { mesh.quad(corners[0], corners[1], corners[2], corners[3], flip: flip) }
        XCTAssertEqual(mesh.vertices, corners + corners)
        XCTAssertEqual(mesh.indices, [0, 1, 2, 0, 2, 3, 5, 6, 7, 5, 7, 4])
    }

    func testStopsBlendBetweenTheirHeights() {
        let grid = TerrainGrid(LoomRecord(["size": .list([.int(1), .int(1)]),
            "colors": .list([.list([.int(2), .string("#646464")]), .list([.int(0), .string("#000000")]), .list([.int(3), .string("#c80000")])])]), trust: .app)
        let red = [-1, 0, 0.5, 1, 2, 2.5, 3, 9].map { grid.color($0, up: 1) & 255 }
        XCTAssertEqual(red, [0, 0, 25, 50, 100, 150, 200, 200])
        XCTAssertEqual([2, 2.5, 3].map { grid.color($0, up: 1) >> 8 & 255 }, [100, 50, 0])
    }

    func testNormalsRoundToTheNearestStep() {
        let halves = (0..<128).flatMap { step -> [Float] in
            let half = (Float(step) + 0.5) / 127
            return [half.nextDown, half, half.nextUp]
        }
        for value in halves + (0...4000).map({ Float($0) / 3000 }) + [Float.greatestFiniteMagnitude, .leastNonzeroMagnitude] {
            for side in [value, -value] {
                let step = UInt32(UInt8(bitPattern: Int8((max(-1, min(1, side)) * 127).rounded())))
                XCTAssertEqual(Vertex3D(.zero, F3(side, 0, 0), 0).normal, step)
                XCTAssertEqual(Vertex3D(.zero, F3(0, side, side), 0).normal, step << 8 | step << 16)
            }
        }
        XCTAssertEqual(Vertex3D(.zero, F3(.nan, 0, 1), 0).normal, 127 << 8)
    }
}
