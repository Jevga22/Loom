import XCTest
@testable import LoomUI

final class FlightStandInsTests: XCTestCase {
    private final class Poster {}
    private final class Picture { var drawn = false }
    private typealias Queue = LoomFlightStandInQueue<Poster, Picture>

    private func check(_ queue: inout Queue, at time: Double, covers: Bool = true) -> Queue.Pass {
        queue.check(at: time, covers: { _, _ in covers }, isDrawn: \.drawn)
    }

    func testAPosterStaysUntilItsPictureIsDrawn() {
        var queue = Queue()
        let poster = Poster(), picture = Picture()
        queue.add(poster, over: picture, until: 10)
        let first = check(&queue, at: 0)
        XCTAssertTrue(first.fading.isEmpty && first.dropped.isEmpty)
        XCTAssertTrue(first.schedulesNext)
        picture.drawn = true
        queue.pollFired()
        let second = check(&queue, at: 1)
        XCTAssertTrue(second.fading.first === poster)
        XCTAssertFalse(second.schedulesNext)
        XCTAssertTrue(check(&queue, at: 2).fading.isEmpty, "a poster fades once")
    }

    func testAPosterFadesAtItsDeadline() {
        var queue = Queue()
        let poster = Poster(), picture = Picture()
        queue.add(poster, over: picture, until: 10)
        XCTAssertTrue(check(&queue, at: 9.99).fading.isEmpty)
        XCTAssertEqual(check(&queue, at: 10).fading.count, 1)
    }

    func testAPosterThatLostItsPlaceIsDroppedWithoutAFade() {
        var queue = Queue()
        let poster = Poster(), picture = Picture()
        picture.drawn = true
        queue.add(poster, over: picture, until: 0)
        let pass = check(&queue, at: 5, covers: false)
        XCTAssertTrue(pass.dropped.first === poster)
        XCTAssertTrue(pass.fading.isEmpty)
        XCTAssertFalse(pass.schedulesNext)
    }

    func testAPosterIsDroppedWithItsPictureAndForgottenWhenReleased() {
        var queue = Queue()
        let kept = Poster(), picture = Picture()
        queue.add(kept, over: Picture(), until: 10)
        queue.add(Poster(), over: picture, until: 10)
        let pass = check(&queue, at: 0)
        XCTAssertEqual(pass.dropped.count, 1)
        XCTAssertTrue(pass.dropped.first === kept)
        XCTAssertFalse(pass.schedulesNext)
    }

    func testOneCheckIsScheduledAtATime() {
        var queue = Queue()
        let posters = [Poster(), Poster()], picture = Picture()
        queue.add(posters[0], over: picture, until: 10)
        XCTAssertTrue(check(&queue, at: 0).schedulesNext)
        queue.add(posters[1], over: picture, until: 10)
        XCTAssertFalse(check(&queue, at: 0.01).schedulesNext)
        queue.pollFired()
        XCTAssertTrue(check(&queue, at: 0.05).schedulesNext)
    }

    func testOnlyTheAlphaOfThePictureCounts() {
        var pixels = Data(repeating: 0, count: LoomPictureSample.bytes)
        XCTAssertFalse(LoomPictureSample.isVisible(rgba: pixels))
        pixels[0] = 255
        XCTAssertFalse(LoomPictureSample.isVisible(rgba: pixels))
        pixels[LoomPictureSample.bytes - 1] = 1
        XCTAssertTrue(LoomPictureSample.isVisible(rgba: pixels))
        XCTAssertFalse(LoomPictureSample.isVisible(rgba: pixels.dropLast()))
        XCTAssertTrue(LoomPictureSample.isVisible(rgba: (Data([9, 9]) + pixels).dropFirst(2)))
    }
}
