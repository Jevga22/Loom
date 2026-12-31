import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class ShaderMachineParityTests: XCTestCase {
    static let sources: [(String, String)] = [
        ("""
        static float wave(float x, float k) { return 0.5 + 0.5 * sin(x * k); }
        LOOM_FILL(parityWaves) {
            float2 p = position / u.size;
            float3 c = float3(wave(p.x, 9), wave(p.y, 5), wave(p.x + p.y, 3));
            for (int i = 0; i < 3; i++) { c = mix(c, c.yzx, 0.25); }
            float a = smoothstep(0.1, 0.9, p.y);
            return half4(half3(c * a), half(a));
        }
        """, ""),
        ("""
        LOOM_FILL(parityGradient) {
            float4 from = loom_color(u.args[0]);
            float4 to = loom_color(u.args[1]);
            float angle = u.args[2].x * 0.0174533;
            float2 p = position / u.size - 0.5;
            float t = clamp(p.x * cos(angle) - p.y * sin(angle) + 0.5, 0.0, 1.0);
            return half4(mix(from, to, t));
        }
        """, ", [0.2, 0.4, 0.9, 1], [1, 0.3, 0.1, 0.8], 30"),
    ]

    func testMetalDrawsThePicturesTheRustMachineIsHeldTo() throws {
        try XCTSkipUnless(LoomShaders.isAvailable, "no Metal device")
        let fixtures = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../rust/compiler/tests/fixtures")
        for ((source, args), file) in zip(Self.sources, ["metal_waves", "metal_gradient"]) {
            let name = String(source[source.range(of: "LOOM_FILL(")!.upperBound...].prefix { $0 != ")" })
            let doc = try LoomCompiler.compile("shader \(name) \"\"\"\n\(source)\n\"\"\"\nMetalView(\"\(name)\"\(args)).frame(width: 32, height: 24).id(\"target\")")
            let shaders = LoomShaderCode.shaders(in: doc.meta)
            var ready = false
            let key = try XCTUnwrap(LoomShaders.library(for: doc.meta, shaders: shaders, portableOnly: false) { ready = true })
            let deadline = Date().addingTimeInterval(20)
            while LoomShaders.shared.pipeline(name, library: key) == nil, !ready, Date() < deadline { RunLoop.main.run(until: Date().addingTimeInterval(0.02)) }
            let image = try ShadedPage(doc, width: 32, height: 24).state.picture()
            let gpu = pixels(image)
            let held = [UInt8](try Data(contentsOf: fixtures.appendingPathComponent("\(file).rgba")))
            XCTAssertEqual(gpu.count, held.count, name)
            let worst = zip(gpu, held).map { abs(Int($0) - Int($1)) }.max() ?? .max
            XCTAssertLessThanOrEqual(worst, 3, name)
        }
    }
}
