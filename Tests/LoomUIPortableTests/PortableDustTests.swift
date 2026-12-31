#if LOOM_PORTABLE
import Foundation
import LoomCore
import LoomNavigation
@_spi(LoomDesktop) @testable import LoomUI
import XCTest

final class PortableDustTests: HeldMotionTestCase {
    private var clock: Double { get { now } set { now = newValue } }
    private let first = CGRect(x: 0, y: 2, width: 40, height: 12), second = CGRect(x: 50, y: 2, width: 20, height: 12)
    private let dust = SpoilerDust.make()

    override func setUp() {
        super.setUp()
        now = LoomHostClock.now + 100
    }

    override func tearDown() {
        LoomPortableInput.shared.reducesMotion = false
        super.tearDown()
    }

    private func cover(_ words: [CGRect], _ color: LoomColor = .white) {
        let area = words.reduce(Float(0)) { $0 + Float($1.width * $1.height) }
        SpoilerDust.update(dust, rect: CGRect(x: 1, y: 2, width: 120, height: 20), color: color, wordRects: words, birthRate: area * Float(SpoilerDustPlan.wordDensity))
    }

    func testOneWordFillsItsFrameWithTheDensityOfThePlan() throws {
        SpoilerDust.update(dust, rect: CGRect(x: 1, y: 2, width: 40, height: 12), color: .white)
        XCTAssertEqual(dust.frame, CGRect(x: 1, y: 2, width: 40, height: 12))
        let word = try XCTUnwrap(dust.words.first)
        XCTAssertEqual(dust.words.count, 1)
        XCTAssertEqual(word.rect, CGRect(x: 2, y: 2, width: 36, height: 8))
        XCTAssertEqual(word.births, 36 * 8 * 0.35, accuracy: 0.001)
        XCTAssertEqual(word.from, -.infinity)
    }

    func testANewColorKeepsTheWords() {
        cover([first, second])
        let words = dust.words
        clock += 3
        cover([first, second], LoomColor(red: 1, green: 0, blue: 0, alpha: 1))
        XCTAssertEqual(dust.words, words)
        XCTAssertEqual(dust.contentsTint, LoomColor(red: 1, green: 0, blue: 0, alpha: 1))
    }

    func testAFrozenLayerGoesOnWhereItStopped() {
        cover([first])
        let start = dust.time()
        clock += 2
        SpoilerDust.freeze(dust, true)
        XCTAssertTrue(dust.isFrozen)
        clock += 10
        XCTAssertEqual(dust.time(), start + 2, accuracy: 1e-6)
        SpoilerDust.freeze(dust, false)
        XCTAssertEqual(dust.time(), start + 2, accuracy: 1e-6)
        clock += 1
        XCTAssertEqual(dust.time(), start + 3, accuracy: 1e-6)
        XCTAssertFalse(dust.isFrozen)
    }

    func testReduceMotionHoldsTheDust() {
        cover([first])
        LoomPortableInput.shared.reducesMotion = true
        let held = dust.time()
        clock += 4
        XCTAssertEqual(dust.time(), held)
        SpoilerDust.freeze(dust, true)
        LoomPortableInput.shared.reducesMotion = false
        XCTAssertEqual(dust.time(), held)
        SpoilerDust.freeze(dust, false)
        clock += 1
        XCTAssertEqual(dust.time(), held + 1, accuracy: 1e-6)
    }

    func testAWordThatLeavesEndsNowAndComesBackAsANewOne() {
        cover([first, second])
        let before = dust.words
        clock += 5
        cover([first])
        XCTAssertEqual(dust.words.map(\.rect), [second, first])
        XCTAssertEqual(dust.words[0].until, clock)
        cover([first, second])
        XCTAssertEqual(dust.words.map(\.rect), [second, first, second])
        XCTAssertFalse(before.map(\.seed).contains(dust.words[2].seed))
    }
}
#endif
