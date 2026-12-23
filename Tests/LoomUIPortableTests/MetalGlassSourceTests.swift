import LoomCore
import XCTest
@testable import LoomUI

final class MetalGlassSourceTests: XCTestCase {
    func testGlassAndPyramidEntryPoints() {
        let program = LoomMetalGlassSource.program
        for name in ["glass_frag", "glass_frag_sdf", "gc_vibrant_frag", "loom_glass_diff_frag"] {
            XCTAssertTrue(program.contains("fragment half4 " + name + "(") || program.contains("fragment float4 " + name + "("), name)
        }
        for name in ["lg_capture", "lg_copy_blur", "lg_downsample"] {
            XCTAssertTrue(LoomMetalGlassSource.pyramid.contains("kernel void " + name + "("), name)
        }
    }

    func testEmbeddedGlowTablesMatchTheirDeclaredSizesAndBytes() {
        let program = LoomMetalGlassSource.program
        for (name, bytes) in [("gc_noise_a", MetalGlassGlowTables.noise), ("gc_shadow_a", MetalGlassGlowTables.shadowTexels)] {
            let declaration = "constant uchar \(name)[\(bytes.count)] = {\(MetalGlassGlowTables.list(bytes))};"
            XCTAssertTrue(program.contains(declaration), name)
        }
    }
}
