import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class ShaderPassPortableTests: XCTestCase {
    func testAxesAndRectParsing() {
        XCTAssertEqual(LoomShaderPass.axes(.double(2), fallback: 1)?.0, 2)
        XCTAssertEqual(LoomShaderPass.axes(.list([.int(2), .int(3)]), fallback: 1)?.1, 3)
        XCTAssertNil(LoomShaderPass.axes(.list([.int(2)]), fallback: 1))
        XCTAssertEqual(LoomShaderPass.rect(nil)!, nil)
        XCTAssertNotNil(LoomShaderPass.rect(.list([.int(0), .int(0), .int(2), .int(3)]))!)
        XCTAssertNil(LoomShaderPass.rect(.list([.int(0), .int(0), .int(0), .int(3)])) as SIMD4<Float>??)
    }

    func testPassValidationAndClamping() throws {
        let value: Value = .record(["blur": .double(1e9), "scale": .double(0.01)])
        let pass = try XCTUnwrap(LoomShaderPass(value, trusted: false, pack: { _ in [] }))
        XCTAssertEqual(pass.radius, LoomShaderPass.maxRadius)
        XCTAssertEqual(pass.scale, LoomShaderPass.minScale)
        XCTAssertNil(LoomShaderPass(.record(["shader": .string("soften")]), trusted: false, pack: { _ in [] }))
    }
}
