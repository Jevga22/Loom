import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class LayoutPassLimitTests: XCTestCase {
    private let screen = CGSize(width: 390, height: 800)

    private func viewCount(_ e: Element) -> Int {
        e.children.reduce(1) { $0 + viewCount($1) }
    }

    func testTheLimitGrowsWithTheNumberOfViews() throws {
        var beyond = 0
        for seed in 0..<UInt64(60) {
            let document = try LoomCompiler.compile(RelayoutFuzzTests.source(RelayoutFuzzTests.tree(seed: seed, wide: true)))
            let runtime = LoomRustSession(document: document)
            let measurer = RelayoutFuzzTests.Measurer()
            let engine = LoomHostLayout(measurer: measurer)
            engine.leastPassLimit = 1
            engine.placePage(runtime, in: screen)
            if engine.measureCount > viewCount(runtime.root) { beyond += 1 }
            var shot = RelayoutFuzzTests.Shot()
            RelayoutFuzzTests.shot(runtime.root, &shot, measurer)
            XCTAssertEqual(shot, RelayoutFuzzTests.fresh(document, [:], screen), "seed \(seed)")
        }
        XCTAssertGreaterThan(beyond, 10)
    }

    func testViewsAreExactAgainAfterAPassThatReachedTheLimit() throws {
        var approximate = 0
        for seed in 0..<UInt64(120) {
            let tree = RelayoutFuzzTests.tree(seed: seed, wide: true)
            tree.kids.append(RelayoutFuzzTests.FNode(.leaf, "Text(extra ? \"some words\" : \"\").frame(width: 40, height: 20)"))
            let document = try LoomCompiler.compile("state extra = false\n" + RelayoutFuzzTests.source(tree))
            let runtime = LoomRustSession(document: document)
            let measurer = RelayoutFuzzTests.Measurer()
            let engine = LoomHostLayout(measurer: measurer)
            (engine.leastPassLimit, engine.measuresPerView) = (viewCount(runtime.root) / 2, 0)
            engine.placePage(runtime, in: screen)
            var shot = RelayoutFuzzTests.Shot()
            RelayoutFuzzTests.shot(runtime.root, &shot)
            if shot != RelayoutFuzzTests.fresh(document, [:], screen) { approximate += 1 }
            engine.leastPassLimit = .max
            let changes = seed % 2 == 0
            runtime.set("extra", .bool(changes))
            runtime.flush()
            let size = changes ? screen : CGSize(width: 391, height: 800)
            engine.placePage(runtime, in: size)
            shot = RelayoutFuzzTests.Shot()
            RelayoutFuzzTests.shot(runtime.root, &shot, measurer)
            XCTAssertTrue(shot == RelayoutFuzzTests.fresh(document, ["extra": .bool(changes)], size), "seed \(seed)")
        }
        XCTAssertGreaterThan(approximate, 10)
    }
}
