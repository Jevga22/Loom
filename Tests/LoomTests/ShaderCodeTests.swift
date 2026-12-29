import Foundation
import LoomCompiler
import XCTest
@testable import LoomCore

final class ShaderCodeTests: XCTestCase {
    func testShadersInMetaAndValueRoundTrip() {
        let a = LoomShaderInfo(name: "alpha", kind: "fill", argCount: 2, colorArgs: [0, 1], source: "LOOM_FILL(alpha) {}", line: 4)
        let b = LoomShaderInfo(name: "beta", kind: "color", argCount: 1, colorArgs: [], source: "LOOM_COLOR_EFFECT(beta) {}", line: 9)
        let meta: LoomRecord = [
            "shaders": .record([
                "beta": b.value,
                "invalid": .record(["source": .string("missing kind")]),
                "alpha": a.value,
            ])
        ]
        XCTAssertEqual(LoomShaderCode.shaders(in: meta), [a, b])
        XCTAssertEqual(LoomShaderCode.shaders(in: [:]), [])
        XCTAssertEqual(LoomShaderCode.shaders(in: ["shaders": .int(1)]), [])

        let minimal = LoomShaderInfo(name: "min", value: .record(["source": .string("s"), "kind": .string("fill")]))
        XCTAssertEqual(minimal, LoomShaderInfo(name: "min", kind: "fill", argCount: 0, colorArgs: [], source: "s", line: 1))
        XCTAssertNil(LoomShaderInfo(name: "bad", value: .string("not a record")))
    }

    func testShaderMetadataIgnoresNumbersOutsideTheIntegerRange() throws {
        func info(_ args: Value, _ color: Value, _ line: Value) -> LoomShaderInfo? {
            LoomShaderInfo(name: "glow", value: .record(["source": .string(""), "kind": .string("fill"), "args": args, "colors": .list([color]), "line": line]))
        }
        func expected(_ args: Int, _ color: Int, _ line: Int) -> LoomShaderInfo {
            LoomShaderInfo(name: "glow", kind: "fill", argCount: args, colorArgs: [color], source: "", line: line)
        }
        for value: Value in [.double(1e19), .double(-1e19), .double(.infinity), .double(.nan), .string("nan")] {
            XCTAssertEqual(info(value, value, value), expected(0, 0, 1), "\(value)")
        }
        XCTAssertEqual(info(.int(.max), .int(.max), .int(.max)), expected(.max, .max, .max))
        XCTAssertEqual(info(.double(2.9), .double(1.9), .double(4.9)), expected(2, 1, 4))

        let source = """
        meta shaders = ["glow": ["source": "", "kind": "fill", "args": 10000000000000000000.0]]
        Text("Hello")
        """
        let doc = try LoomCompiler.compile(source, trust: .untrusted)
        XCTAssertEqual(LoomShaderCode.shaders(in: doc.meta), [LoomShaderInfo(name: "glow", kind: "fill", argCount: 0, colorArgs: [], source: "", line: 1)])
    }

    func testShaderMetadataWithUnrepresentableNumbersFallsBackToDefaults() throws {
        for number in ["99999999999999999999.0", "\"-1e300\"", "\"inf\"", "\"nan\""] {
            let source = """
            meta shaders = ["tint": ["source": "s", "kind": "fill", "args": \(number), "colors": [\(number), 2], "line": \(number)]]
            Text("a")
            """
            let compiled = try LoomCompiler.compile(source, trust: .untrusted)
            let document = try Document(data: compiled.encoded())
            let expected = LoomShaderInfo(name: "tint", kind: "fill", argCount: 0, colorArgs: [0, 2], source: "s", line: 1)
            XCTAssertEqual(LoomShaderCode.shaders(in: document.meta), [expected], number)
        }
    }
}
