import Foundation
import XCTest
import LoomCore
@testable import LoomUI

final class IconRasterCacheTests: XCTestCase {
    private final class Prepared {
        let icon: LoomVector
        init(_ icon: LoomVector) { self.icon = icon }
    }

    private struct Drawing: Equatable {
        let icon: UInt64
        let width: Int
        let mask: Bool
    }

    private final class Recorder {
        let cache: LoomIconRasterCache<Prepared>
        var preparations: [UInt64] = []
        var drawings: [Drawing] = []
        var draws: (Drawing) -> LoomPixelImage? = { _ in nil }

        init(byteLimit: Int = 1 << 20, countLimit: Int = 16) {
            cache = LoomIconRasterCache(byteLimit: byteLimit, countLimit: countLimit)
        }

        @discardableResult
        func image(_ icon: LoomVector, _ width: Int, mask: Bool = true) -> LoomPixelImage? {
            cache.image(icon, width: width, height: 8, mask: mask, prepare: {
                preparations.append(icon.digest)
                return Prepared(icon)
            }) { prepared in
                let drawing = Drawing(icon: prepared.icon.digest, width: width, mask: mask)
                drawings.append(drawing)
                return draws(drawing)
            }
        }
    }

    private func icon(_ width: Float) -> LoomVector {
        var content = VectorContent()
        content.width = width
        content.height = 8
        return LoomVector(content)
    }

    func testBothScalesOfAnIconShareOnePreparation() {
        let recorder = Recorder(), star = icon(10)
        recorder.image(star, 10)
        recorder.image(star, 20)
        XCTAssertEqual(recorder.preparations, [star.digest])
        recorder.image(star, 30)
        XCTAssertEqual(recorder.preparations, [star.digest, star.digest], "the paths are released after the second scale")
        XCTAssertEqual(recorder.drawings.map(\.width), [10, 20, 30])
    }

    func testOnlyTheLatestIconKeepsItsPreparation() {
        let recorder = Recorder(), star = icon(10), dot = icon(12)
        recorder.image(star, 10)
        recorder.image(dot, 10)
        recorder.image(star, 20)
        recorder.image(star, 30)
        recorder.image(dot, 20)
        XCTAssertEqual(recorder.preparations, [star.digest, dot.digest, star.digest, dot.digest])
        XCTAssertEqual(recorder.drawings.map(\.icon), [star.digest, dot.digest, star.digest, star.digest, dot.digest])
    }

    func testAnIconThatCannotBeDrawnIsNotTriedAgain() {
        let recorder = Recorder(), star = icon(10)
        for _ in 0..<3 { XCTAssertNil(recorder.image(star, 10)) }
        XCTAssertEqual(recorder.drawings.count, 1)
        XCTAssertEqual(recorder.cache.statistics, LoomIconRasterStatistics(hits: 2, misses: 1, bytes: 0, count: 1))
    }

    func testMasksAndColourRastersOfOneSizeAreSeparate() {
        let recorder = Recorder(), star = icon(10)
        recorder.image(star, 10, mask: true)
        recorder.image(star, 10, mask: false)
        recorder.image(star, 10, mask: true)
        XCTAssertEqual(recorder.drawings, [Drawing(icon: star.digest, width: 10, mask: true), Drawing(icon: star.digest, width: 10, mask: false)])
        XCTAssertEqual(recorder.cache.statistics.count, 2)
    }

    func testClearingDropsImagesAndPreparationButKeepsTheCounters() {
        let recorder = Recorder(), star = icon(10)
        recorder.image(star, 10)
        recorder.image(star, 10)
        recorder.cache.removeAll()
        XCTAssertEqual(recorder.cache.statistics, LoomIconRasterStatistics(hits: 1, misses: 1, bytes: 0, count: 0))
        recorder.image(star, 20)
        XCTAssertEqual(recorder.preparations.count, 2)
        XCTAssertEqual(recorder.cache.statistics, LoomIconRasterStatistics(hits: 1, misses: 2, bytes: 0, count: 1))
    }

    func testTheCountLimitDropsTheOldestRaster() {
        let recorder = Recorder(countLimit: 2), star = icon(10)
        for width in [10, 20, 30, 20, 10] { recorder.image(star, width) }
        XCTAssertEqual(recorder.drawings.map(\.width), [10, 20, 30, 10])
        XCTAssertEqual(recorder.cache.statistics.count, 2)
    }

    func testConcurrentRequestsDrawOnce() {
        let recorder = Recorder(), star = icon(10)
        DispatchQueue.concurrentPerform(iterations: 64) { _ in recorder.image(star, 10) }
        XCTAssertEqual(recorder.drawings.count, 1)
        XCTAssertEqual(recorder.cache.statistics.hits, 63)
    }

    #if !canImport(CoreGraphics)
    func testKnownRastersAreReturnedAndTheByteLimitCountsTheirRows() throws {
        let recorder = Recorder(byteLimit: 128), star = icon(10)
        let small = try XCTUnwrap(LoomPixelImage(width: 1, height: 8, bytesPerRow: 8, pixels: [UInt8](repeating: 0, count: 64)))
        let large = try XCTUnwrap(LoomPixelImage(width: 2, height: 8, bytesPerRow: 16, pixels: [UInt8](repeating: 0, count: 128)))
        recorder.draws = { $0.width == 1 ? small : large }
        XCTAssertTrue(recorder.image(star, 1) === small)
        XCTAssertTrue(recorder.image(star, 1) === small)
        XCTAssertEqual(recorder.cache.statistics.bytes, 64)
        XCTAssertTrue(recorder.image(star, 2) === large)
        XCTAssertEqual(recorder.cache.statistics, LoomIconRasterStatistics(hits: 1, misses: 2, bytes: 128, count: 1))
    }
    #endif
}
