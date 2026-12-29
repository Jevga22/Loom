import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class GlassWaveModelTests: XCTestCase {
    func testSeedsRepeatAndUnseededModelsDiffer() {
        let spec = LoomGlassWaveSpec()
        func shape(_ seed: Int?) -> [Float] { LoomGlassWaveModel(seed: seed).parameters(width: 200, spec: spec) }
        XCTAssertEqual(shape(7), shape(7))
        XCTAssertNotEqual(shape(7), shape(8))
        XCTAssertNotEqual(shape(nil), shape(nil))
    }

    func testCopiedModelsAdvanceIndependentlyFromTheSameRandomState() {
        let spec = LoomGlassWaveSpec()
        var bar = LoomGlassWaveModel(seed: .max)
        bar.advance(by: 0.6)
        var another = bar
        another.setLevel(1)
        another.advance(by: 2)
        XCTAssertEqual(bar.target, 0)
        XCTAssertNotEqual(bar.parameters(width: 180, spec: spec), another.parameters(width: 180, spec: spec))
        bar.setLevel(1)
        bar.advance(by: 2)
        XCTAssertEqual(bar.parameters(width: 180, spec: spec), another.parameters(width: 180, spec: spec))
        var disc = LoomGlassDiscModel(seed: 0)
        var lifted = disc
        lifted.setActive(true)
        lifted.advance(by: 1.5)
        XCTAssertTrue(disc.settled)
        XCTAssertFalse(disc.active)
        XCTAssertNotEqual(disc.presence, lifted.presence)
        disc.setActive(true)
        disc.advance(by: 1.5)
        XCTAssertEqual(disc.parameters(disc: 60, flat: false), lifted.parameters(disc: 60, flat: false))
    }

    func testTheSpecReadsItsArgumentsAndTheNaturalHeight() throws {
        XCTAssertEqual(LoomGlassWaveSpec().overflow, ceil(20 * 1.7 * 0.25 * 1.3 + 16 + 2 + 18 + 0.5))
        let runtime = try loomRuntime("state l = 0.5\nGlassWave(level: l, max: 2, crests: 2, rest: 40, travel: 0, colors: [\"red\", \"#0000ff\"], seed: 3)", encoded: true)
        let style = try XCTUnwrap(([runtime.root] + runtime.root.children).first { $0.kind == .glassWave }).style
        XCTAssertEqual(style.value, 0.5)
        let spec = LoomGlassWaveSpec(style.glassWave)
        XCTAssertEqual([spec.rest, spec.maxLevel, spec.travel, spec.amplitude], [40, 2, 0, 20])
        XCTAssertEqual([spec.crests, spec.seed], [2, 3])
        XCTAssertEqual(spec.colors.count, 2)
        XCTAssertFalse(spec.flat)
        XCTAssertTrue(spec.animated)
        XCTAssertFalse(PropKey.value.affectsLayout, "a level change lays nothing out")
        for bad in ["GlassWave(0.5)", "GlassWave(level: 1, level: 2)", "GlassWave(speed: 1)"] { XCTAssertThrowsError(try LoomCompiler.compile(bad), bad) }
        let flat = LoomGlassWaveModel(seed: 1).parameters(width: 100, spec: LoomGlassWaveSpec(["flat": true]))
        XCTAssertTrue(stride(from: 1, to: 24, by: 2).allSatisfy { flat[$0] == 0 })
    }
}
