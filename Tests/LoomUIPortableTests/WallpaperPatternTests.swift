import LoomApp; import LoomCore
import XCTest
@testable import LoomUI

final class WallpaperPatternTests: XCTestCase {
    private final class Source: LoomImageSource {
        struct Load {
            let name: String
            let size: CGSize
            let scale: CGFloat
            let deliver: (LoomPixelImage?, Bool) -> Void
        }

        var loads: [Load] = []
        var cancelled: [Int] = []
        var ready: LoomPixelImage?

        func handles(_ name: String) -> Bool { true }

        func loadImage(_ name: String, size: CGSize, scale: CGFloat, update: @escaping (LoomPixelImage?, Bool) -> Void) -> LoomImageRequest? {
            let index = loads.count
            loads.append(Load(name: name, size: size, scale: scale, deliver: update))
            if let ready { update(ready, false) }
            return LoomImageRequest { [weak self] in self?.cancelled.append(index) }
        }
    }

    private let size = CGSize(width: 100, height: 200)

    func testAReadyPatternIsReturnedAtOnceAndLoadedOnce() throws {
        let source = Source(), pattern = LoomWallpaperPattern(), dots = try image()
        source.ready = dots
        var arrivals = 0
        for _ in 0 ..< 2 { XCTAssertTrue(pattern.load("dots", from: source, size: size, scale: 2) { arrivals += 1 } === dots) }
        XCTAssertEqual(arrivals, 0)
        XCTAssertEqual(source.loads.map(\.name), ["dots"])
        XCTAssertEqual(source.loads.first?.size, size)
        XCTAssertEqual(source.loads.first?.scale, 2)
        XCTAssertEqual(source.cancelled, [])
    }

    func testALatePatternAsksForARedrawAndAnOldOneIsIgnored() throws {
        let source = Source(), pattern = LoomWallpaperPattern(), dots = try image(), waves = try image()
        var arrivals: [String] = []
        XCTAssertNil(pattern.load("dots", from: source, size: size, scale: 2) { arrivals.append("dots") })
        XCTAssertNil(pattern.load("waves", from: source, size: size, scale: 2) { arrivals.append("waves") })
        XCTAssertEqual(source.cancelled, [0])
        source.loads[0].deliver(dots, false)
        XCTAssertNil(pattern.image)
        source.loads[1].deliver(waves, false)
        XCTAssertTrue(pattern.image === waves)
        XCTAssertEqual(arrivals, ["waves"])
    }

    func testAPatternIsLoadedAgainOnlyWhenItNeedsMorePixels() throws {
        let source = Source(), pattern = LoomWallpaperPattern(), dots = try image(), sharp = try image()
        var arrivals = 0
        func load(_ size: CGSize, _ scale: CGFloat) -> LoomPixelImage? { pattern.load("dots", from: source, size: size, scale: scale) { arrivals += 1 } }
        XCTAssertNil(load(.zero, 1))
        XCTAssertNil(load(size, 1))
        XCTAssertEqual(source.cancelled, [0])
        guard source.loads.count == 2 else { return XCTFail("a bigger size loaded nothing") }
        source.loads[1].deliver(dots, false)
        XCTAssertTrue(load(CGSize(width: 90, height: 200), 1) === dots)
        XCTAssertEqual(source.loads.count, 2)
        XCTAssertTrue(load(size, 2) === dots)
        XCTAssertEqual(source.loads.last?.scale, 2)
        source.loads[1].deliver(nil, false)
        source.loads[2].deliver(nil, false)
        XCTAssertTrue(pattern.image === dots)
        source.loads[2].deliver(sharp, false)
        XCTAssertTrue(pattern.image === sharp)
        XCTAssertEqual(arrivals, 2)
        XCTAssertTrue(load(CGSize(width: 101, height: 10), 2) === sharp)
        XCTAssertEqual(source.loads.last?.size, CGSize(width: 101, height: 10))
    }

    func testDroppingAPatternCancelsItsRequest() throws {
        let source = Source(), pattern = LoomWallpaperPattern(), dots = try image()
        pattern.drop()
        XCTAssertNil(pattern.load("dots", from: source, size: size, scale: 2) { XCTFail() })
        pattern.drop()
        XCTAssertEqual(pattern.name, "")
        XCTAssertEqual(source.cancelled, [0])
        source.loads[0].deliver(dots, false)
        XCTAssertNil(pattern.image)
        XCTAssertNil(pattern.load("dots", from: source, size: size, scale: 2) {})
        XCTAssertEqual(source.loads.count, 2)
        source.loads[1].deliver(dots, false)
        XCTAssertNil(pattern.load("waves", from: source, size: size, scale: 2) {})
    }

    func testAPatternThatGoesAwayCancelsItsRequest() {
        let source = Source()
        do {
            let pattern = LoomWallpaperPattern()
            XCTAssertNil(pattern.load("dots", from: source, size: size, scale: 2) {})
            XCTAssertEqual(source.cancelled, [])
        }
        XCTAssertEqual(source.cancelled, [0])
    }
}
