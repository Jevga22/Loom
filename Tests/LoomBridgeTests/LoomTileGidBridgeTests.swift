import Foundation
import LoomBridge
@testable import LoomGame
import XCTest

final class LoomTileGidBridgeTests: XCTestCase {
    private func text(_ gids: [UInt32]) -> String {
        let layer = LoomTileLayer(name: "", width: gids.count, height: 1, gids: gids)
        return LoomTilemap(width: gids.count, height: 1, tileWidth: 1, tileHeight: 1, layers: [layer]).encodedGids(layer: 0)
    }

    func testAMapIsReadOnlyFromItsExactText() {
        let gids: [UInt32] = [1, 1, 2, 3, 3, 3]
        XCTAssertEqual(text(gids), "AgEBAgMD")
        XCTAssertEqual(LoomTilemap.canonicalGids("AgEBAgMD", count: 6), gids)
        XCTAssertEqual(LoomTilemap.canonicalGids("", count: 0), [])
        for broken in ["", "AgEBAg", "AgEBAgM", "AgEBAgM=", " AgEBAgMD", "AgEBAgMD\n", "AgEB\nAgMD", "AgEB\r\nAgMD", "AgEBAgMD====", "AgEBAg-_", "AgEB\0gMD", "AgEBAgMé", "AgEBAgMDAA==", "AgEBAgMDAAA="] {
            XCTAssertNil(LoomTilemap.canonicalGids(broken, count: 6), broken.debugDescription)
        }
        for count in [Int.min, -1, 0, 5, 7, LoomTilemap.maxCells, LoomTilemap.maxCells + 1, .max] {
            XCTAssertNil(LoomTilemap.canonicalGids("AgEBAgMD", count: count), "\(count)")
        }
        XCTAssertNil(LoomTilemap.canonicalGids(" ", count: 0))
        XCTAssertNil(LoomTilemap.canonicalGids(String(repeating: "A", count: 1 << 22), count: 1))
    }

    func testThePublicDecoderStillTakesWhatFoundationTakes() {
        XCTAssertEqual(LoomTilemap.decodeGids("AQc=", count: 1), [7])
        for loose in ["AQd=", "AQc=="] {
            XCTAssertNil(LoomTilemap.canonicalGids(loose, count: 1))
            XCTAssertEqual(LoomTilemap.decodeGids(loose, count: 1) != nil, Data(base64Encoded: loose) != nil, loose)
        }
        XCTAssertNil(LoomTilemap.decodeGids("AQd=", count: 2))
    }

    func testTheLargestMapGoesThereAndBack() {
        let gids = (0..<LoomTilemap.maxCells).map { UInt32(truncatingIfNeeded: $0 &* 2_654_435_761) }
        let layer = LoomTileLayer(name: "", width: 1024, height: 1024, gids: gids)
        let encoded = LoomTilemap(width: 1024, height: 1024, tileWidth: 1, tileHeight: 1, layers: [layer]).encodedGids(layer: 0)
        XCTAssertEqual(LoomTilemap.canonicalGids(encoded, count: gids.count), gids)
    }

    func testManyThreadsReadAndWriteAtOnce() {
        DispatchQueue.concurrentPerform(iterations: 200) { index in
            let gids = (0..<500).map { UInt32($0 / (index % 9 + 1) + index) }
            XCTAssertEqual(LoomTilemap.canonicalGids(text(gids), count: 500), gids)
        }
    }
}
