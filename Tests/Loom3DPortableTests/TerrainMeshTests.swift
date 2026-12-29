import XCTest
import LoomSIMD
@testable import Loom3D
import LoomCore

final class TerrainMeshTests: XCTestCase {
    func testNoiseCanSampleOnePointOrOneAxis() {
        let noise = TerrainNoise(seed: 7, amplitude: 6, scale: 24, octaves: 4)
        XCTAssertEqual(noise.heights(width: 0, depth: 0, cell: 1).map(\.bitPattern), [0x405ed172])
        let cell: Float = 0.75
        XCTAssertEqual(noise.heights(width: 8, depth: 0, cell: cell).map(\.bitPattern),
                       (0...8).map { noise.height(Float($0) * cell, 0).bitPattern })
        XCTAssertEqual(noise.heights(width: 0, depth: 8, cell: cell).map(\.bitPattern),
                       (0...8).map { noise.height(0, Float($0) * cell).bitPattern })
    }

    func testNoiseRejectsInvalidDimensionsAndDiscardsFailedHeightMaps() {
        let noise = TerrainNoise(seed: 7, amplitude: 6, scale: 24, octaves: 4)
        XCTAssertTrue(noise.heights(width: Int.max, depth: 1, cell: 1).isEmpty)
        XCTAssertTrue(noise.heights(width: 1, depth: -1, cell: 1).isEmpty)
        XCTAssertEqual(noise.height(.infinity, 0), 0)
        XCTAssertEqual(noise.height(0, .greatestFiniteMagnitude), 0)
        let heights = noise.heights(width: 256, depth: 256, cell: .nan)
        XCTAssertEqual(heights.count, 257 * 257)
        XCTAssertTrue(heights.allSatisfy { $0 == 0 })
    }

    func testTerrainVisibilityKeepsTheShadowMarginAndClipsOnlyColor() {
        let planes = M3D.frustumPlanes(M3D.identity)
        func visibility(_ x: Float, _ margin: Float) -> TerrainVisibility {
            TerrainVisibility(planes: planes, lo: F3(x, 0, 0), hi: F3(x + 0.5, 0.5, 0.5), margin: margin)
        }
        XCTAssertEqual(visibility(0, 2), .color)
        XCTAssertEqual(visibility(1, 2), .color)
        XCTAssertEqual(visibility(1.1, 0), .hidden)
        XCTAssertEqual(visibility(2.5, 2), .shadow)
        XCTAssertEqual(visibility(3.1, 2), .hidden)
    }

    func testEditedRowsReconstructFullPagesAcrossAChunkSeam() throws {
        final class Upload: TerrainUpload3D { let vertexBytes = 0 }
        var grid = TerrainGrid(LoomRecord(["size": .list([.int(64), .int(32)]), "cell": .double(0.5),
            "height": .record(LoomRecord(["case": .string("noise"), "seed": .int(93)])),
            "colors": .list([.list([.int(0), .string("#111111")]), .list([.int(1), .string("#eeeeee")])])]), trust: .app)
        let original = grid.samples!.heights
        let before = [0, 1].map { index -> [UInt32] in
            var words: [UInt32] = []
            _ = TerrainTile(grid, chunk: index).appendSmooth(to: &words)
            return words
        }
        for center: Float in [0, 0.5, -1.5] {
            _ = grid.sculpt(x: center, z: 7, radius: 2, amount: 0.1, transform: M3D.identity)
        }
        let base = TerrainBaseVertices(upload: Upload(), offset: 9)
        let sources = [base.offset, base.offset + UInt32(TerrainTile.smoothWordCount)]
        let tiles = TerrainTile.smoothPage(grid, [0, 1], heights: grid.samples!.heights,
                                          base: base, offsets: sources, original: original)
        XCTAssertEqual(tiles.map(\.index), [0, 1])
        let page = try XCTUnwrap(tiles.first?.entry.terrainPage)
        XCTAssertTrue(page.terrainBase?.upload === base.upload)
        let patch = try XCTUnwrap(page.terrainWords)
        for index in 0..<2 {
            let tile = TerrainTile(grid, chunk: index)
            var expected: [UInt32] = []
            _ = tile.appendSmooth(to: &expected)
            let entry = try XCTUnwrap(tiles.first { $0.index == index }?.entry)
            XCTAssertTrue(entry.terrainPage === page)
            let offset = Int(entry.vertexOffset)
            XCTAssertEqual(patch[offset], sources[index])
            func vertex(_ words: [UInt32], start: Int, index: Int) -> [UInt32] {
                let pair = start + index / 2 * 5
                let first = words[pair + 1], second = words[pair + 2], middle = words[pair + 3], last = words[pair + 4]
                let normal = index.isMultiple(of: 2) ? first & 0xffffff : middle >> 16 | (last & 255) << 16
                let color = index.isMultiple(of: 2) ? first >> 24 | second << 8 : last >> 8
                let height = index.isMultiple(of: 2) ? words[pair] : second >> 16 | middle << 16
                return [height, normal, color | 0xff000000]
            }
            var changed = 0
            for z in 0..<33 {
                let header = patch[offset + 1 + z]
                let first = Int(header & 63), end = Int(header >> 6 & 63), row = offset + Int(header >> 12)
                for x in 0..<33 {
                    let i = z * 33 + x
                    let value: [UInt32]
                    if x >= first && x < end {
                        value = vertex(patch, start: row, index: i - ((z * 33 + first) / 2) * 2)
                        changed += 1
                    } else {
                        value = vertex(before[index], start: 66, index: i)
                    }
                    XCTAssertEqual(value, vertex(expected, start: 66, index: i))
                }
            }
            XCTAssertGreaterThan(changed, 0)
            XCTAssertLessThan(changed, 33 * 33 / 4)
        }
    }

    func testAppendingPackedTilesPreservesExistingWordsAndMatchesPage() throws {
        let grid = TerrainGrid(LoomRecord(["size": .list([.int(64), .int(32)]),
            "height": .record(LoomRecord(["case": .string("noise"), "seed": .int(93)]))]), trust: .app)
        let heights = try XCTUnwrap(grid.samples?.heights)
        var appended: [UInt32] = [101, 201]
        let first = TerrainTile(grid, chunk: 1).appendSmooth(to: &appended)
        let second = TerrainTile(grid, chunk: 0).appendSmooth(to: &appended)
        let page = TerrainTile.smoothPage(grid, [1, 0], heights: heights)
        let words = try XCTUnwrap(page.first?.entry.terrainPage?.terrainWords)
        XCTAssertEqual(appended, [101, 201] + words)
        XCTAssertEqual(page.map { $0.entry.vertexOffset }, [0, UInt32(TerrainTile.smoothWordCount)])
        XCTAssertEqual(page.map { $0.entry.lo }, [first.lo, second.lo])
        XCTAssertEqual(page.map { $0.entry.hi }, [first.hi, second.hi])
    }

    func testInvalidTileDoesNotDropItsValidNeighbor() throws {
        for blocks in [false, true] {
            var grid = TerrainGrid(LoomRecord(["size": .list([.int(64), .int(32)]),
                "style": .string(blocks ? "blocks" : "smooth")]), trust: .app)
            let original = try XCTUnwrap(grid.samples?.heights)
            var malformed = original
            malformed[0] = 1025
            grid.useHeights(malformed)
            let heights = try XCTUnwrap(grid.samples?.heights)
            XCTAssertEqual(heights[0], 1025)
            XCTAssertNil(grid.surface(grid.originX, grid.originZ))
            XCTAssertNotNil(grid.surface(0, 0))
            func page(_ indices: [Int], heights: [Float]) -> [(index: Int, entry: MeshEntry)] {
                if blocks { return TerrainTile.entries(grid, indices, heights: heights) }
                return TerrainTile.smoothPage(grid, indices, heights: heights)
            }
            let expected = try XCTUnwrap(page([1], heights: original).first?.entry)
            for indices in [[0, 1], [1, 0]] {
                let tiles = page(indices, heights: heights)
                XCTAssertEqual(tiles.map { $0.index }, [1])
                let entry = try XCTUnwrap(tiles.first?.entry)
                XCTAssertEqual(entry.lo, expected.lo)
                XCTAssertEqual(entry.hi, expected.hi)
                XCTAssertEqual(entry.triangles, expected.triangles)
                XCTAssertEqual(entry.terrainPage?.terrainWords, expected.terrainPage?.terrainWords)
            }
        }
    }

    func testBridgeMeshRejectsInvalidBoundsWithValidGeometry() {
        let points: [[Float]] = [[0, 0, 0], [1, 0, 0], [0, 1, 0]]
        let vertices: [UInt32] = points.flatMap { $0.map(\.bitPattern) + [UInt32(0), UInt32.max] }
        let bounds: [Float] = [0, 0, 0, 1, 1, 0]
        func decode(_ bounds: [Float]) -> MeshData {
            let words: [UInt32] = [99, 3, 3] + bounds.map(\.bitPattern) + vertices + [0, 1, 2]
            return MeshData.bridgeMesh(words.dropFirst())
        }
        XCTAssertEqual(decode(bounds).indices, [0, 1, 2])
        for (index, value) in [(0, Float.nan), (0, -.infinity), (4, .infinity), (5, -1)] {
            var malformed = bounds
            malformed[index] = value
            let mesh = decode(malformed)
            XCTAssertTrue(mesh.vertices.isEmpty)
            XCTAssertTrue(mesh.indices.isEmpty)
        }
    }

    func testSmoothTileHaloClampsAtEveryEdgeOfThinTerrain() {
        for (width, depth) in [(1, 37), (37, 1)] {
            let terrain = TerrainGrid(LoomRecord([
                "size": .list([.int(width), .int(depth)]),
                "height": .record(LoomRecord(["case": .string("noise"), "seed": .int(93)])),
            ]), trust: .app)
            for index in 0..<(terrain.chunksX * terrain.chunksZ) {
                let tile = TerrainTile(terrain, chunk: index)
                for j in (tile.z.lowerBound - 1)...(tile.z.upperBound + 1) {
                    for i in (tile.x.lowerBound - 1)...(tile.x.upperBound + 1) {
                        let corner = terrain.sample(min(max(i, 0), width), min(max(j, 0), depth))
                        XCTAssertEqual(tile.height(i, j).bitPattern, corner.bitPattern)
                    }
                }
            }
        }
    }

    func testTrustAndNonFiniteRuntimeValues() {
        for trust in LoomTrust.allCases {
            let g = TerrainGrid(LoomRecord(["size": .list([.double(1e300), .int(-5)]), "cell": .double(.nan), "step": .double(-1),
                "height": .record(LoomRecord(["case": .string("noise"), "scale": .double(0), "octaves": .int(Int.max),
                                             "amplitude": .double(.infinity), "seed": .double(1e300)]))]), trust: trust)
            XCTAssertEqual(g.width, LoomTerrainLimits.cells(trust))
            XCTAssertEqual(g.depth, 1)
            XCTAssertEqual(g.cell, 1)
            XCTAssertEqual(g.step, 0.01)
            XCTAssertTrue(g.sample(g.width, 1).isFinite)
            XCTAssertNil(g.surface(.infinity, .nan))
        }
    }

    func testReleaseBuildTimes() throws {
        guard ProcessInfo.processInfo.environment["LOOM_TERRAIN_BENCH"] != nil else { return }
        for trust in LoomTrust.allCases {
            for style in ["smooth", "blocks"] {
                let n = LoomTerrainLimits.cells(trust)
                let start = DispatchTime.now().uptimeNanoseconds
                let grid = TerrainGrid(LoomRecord(["size": .list([.int(n), .int(n)]), "cell": .double(0.5), "style": .string(style),
                    "height": .record(LoomRecord(["case": .string("noise"), "seed": .int(7), "amplitude": .int(6), "scale": .int(24), "octaves": .int(4)])),
                    "colors": .list([.list([.int(0), .string("#3a7d44")]), .list([.int(4), .string("#8b8b8b")]), .list([.double(5.5), .string("#ffffff")])])]), trust: trust)
                let preparation = Double(DispatchTime.now().uptimeNanoseconds - start) / 1e6
                var durations: [Double] = []
                var triangles = 0
                for i in 0..<(grid.chunksX * grid.chunksZ) {
                    let start = DispatchTime.now().uptimeNanoseconds
                    let tile = TerrainTile(grid, chunk: i)
                    if tile.fullSmooth {
                        var words: [UInt32] = []
                        words.reserveCapacity(TerrainTile.smoothWordCount)
                        triangles += tile.appendSmooth(to: &words).triangles
                        withExtendedLifetime(words) {}
                    } else {
                        triangles += tile.blockEntry().triangles
                    }
                    durations.append(Double(DispatchTime.now().uptimeNanoseconds - start) / 1e6)
                }
                print("terrain-mesh \(trust.name) \(style) heightsMs \(preparation) triangles \(triangles) totalMs \(durations.reduce(0, +)) maxChunkMs \(durations.max() ?? 0)")
            }
        }
    }
}
