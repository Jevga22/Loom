@testable import Loom3D
import LoomCore
import LoomSIMD
import XCTest

final class TerrainParticleReferenceTests: XCTestCase {
    func testARaggedGridFillsMissingSamplesAndRoundsBlockHeights() {
        let rows: [Value] = [.list([.double(-0.25), .double(0.25), .double(1.25), .int(42)]), .null, .list([.int(2000)])]
        let grid = TerrainGrid(LoomRecord(["size": .list([.int(2), .int(2)]), "style": "blocks",
            "height": ["case": "grid", "_0": .list(rows)]]), trust: .app)

        let samples = (0...2).flatMap { z in (0...2).map { grid.sample($0, z) } }

        XCTAssertEqual(grid.makeHeights(), [-0.25, 0.25, 1.25, 0, 0, 0, 1024, 0, 0])
        XCTAssertEqual(samples, [-0.5, 0.5, 1.5, 0, 0, 0, 1024, 0, 0])
        XCTAssertEqual(grid.surface(1, -1)?.height, 0.5)
        XCTAssertNil(grid.surface(Float(1).nextUp.nextUp, -1))
    }
}
