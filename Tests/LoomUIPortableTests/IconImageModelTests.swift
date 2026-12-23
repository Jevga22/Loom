import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class IconImageModelTests: XCTestCase {
    private final class Mask: LoomIconPixels {
        let pixelsWide: Int
        let pixelsHigh: Int
        init(_ side: Int) { (pixelsWide, pixelsHigh) = (side, side) }
    }

    private final class Raster {}
    private final class Picture {}
    private typealias Model = LoomIconImageModel<Mask, Raster>

    private func model() -> Model {
        let model = Model()
        model.start(.init(vector: LoomVector(VectorContent()), scaling: .raster, raster: Raster()))
        return model
    }

    func testEachScaleIsDrawnOnce() {
        let model = model()
        var drawn: [Int] = []
        for scale in [2, 1, 2, 3, 0, 1] {
            model.prepare(scale: scale) { source in
                XCTAssertEqual(source.scaling, .raster)
                drawn.append(scale)
                return .mask(Mask(16 * scale))
            }
        }
        XCTAssertEqual(drawn, [2, 1])
        XCTAssertEqual(model.scales, [1, 2])
    }

    func testAFailedPictureIsTriedAgainAndAnImageWithoutAVectorHoldsNothing() {
        let model = model()
        model.prepare(scale: 2) { _ in nil }
        XCTAssertEqual(model.scales, [])
        model.prepare(scale: 2) { _ in .colored }
        XCTAssertEqual(model.scales, [2])
        let empty = Model()
        empty.prepare(scale: 1) { _ in
            XCTFail("there is nothing to draw")
            return .colored
        }
        XCTAssertEqual(empty.scales, [])
    }

    func testAMaskStandsForThePictureOfItsPixelSize() {
        let model = model()
        let small = Mask(16)
        model.prepare(scale: 1) { _ in .mask(small) }
        model.prepare(scale: 2) { _ in .colored }
        XCTAssertTrue(model.mask(width: 16, height: 16) === small)
        XCTAssertNil(model.mask(width: 32, height: 32), "a coloured picture has no mask")
        XCTAssertNil(model.mask(width: 0, height: 0), "a picture that matches the device has no pixels of its own")
    }

    func testChoosingAPictureCanPrepareScalesOnTheSameThread() {
        let model = model()
        let scales: [Int] = model.exclusively {
            for scale in LoomIconRasterPolicy.scales(density: nil) { model.prepare(scale: scale) { _ in .colored } }
            return model.scales
        }
        XCTAssertEqual(scales, [1, 2])
    }

    func testScalesPreparedFromManyThreadsAreDrawnOnce() {
        let model = model()
        let count = NSLock()
        var drawn = 0
        DispatchQueue.concurrentPerform(iterations: 32) { index in
            model.prepare(scale: index % 2 + 1) { _ in
                count.lock()
                drawn += 1
                count.unlock()
                return .mask(Mask(16))
            }
        }
        XCTAssertEqual(drawn, 2)
        XCTAssertEqual(model.scales, [1, 2])
    }

    func testAColouredPictureLivesOnlyWhileSomeoneHoldsIt() {
        let memo = LoomWeakMemo<Picture>()
        var made = 0
        func make() -> Picture? {
            made += 1
            return Picture()
        }
        var held = memo.value(make)
        XCTAssertTrue(memo.value(make) === held)
        XCTAssertEqual(made, 1)
        XCTAssertTrue(memo.isHeld)
        held = nil
        XCTAssertFalse(memo.isHeld)
        XCTAssertNil(memo.value { nil })
        held = memo.value(make)
        XCTAssertEqual(made, 2)
    }
}
