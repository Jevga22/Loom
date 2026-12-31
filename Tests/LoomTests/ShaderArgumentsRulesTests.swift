@testable import LoomCore
import XCTest

final class ShaderArgumentsRulesTests: XCTestCase {
    func testSpecScatterPassAndMosaicRules() {
        let spec = LoomShaderSpec(.record(["value": .string("wave"), "fill": .bool(true), "still": .bool(true), "fps": .double(300)]))
        XCTAssertEqual(spec.name, "wave")
        XCTAssertTrue(spec.fill && spec.still)
        XCTAssertEqual(spec.clampedFps, 240)
        XCTAssertEqual(LoomShaderSpec(.string("tint")).name, "tint")
        XCTAssertEqual(LoomShaderSpec.seconds(from: 12.5, still: true, moving: false), 0)
        XCTAssertEqual(LoomShaderSpec.seconds(from: 3602.5, still: true, moving: true), 2.5)
    }
}
