import CLoomHost
import Foundation
import LoomCompiler
@testable import LoomCore
@testable import LoomDesktop
@testable import LoomRenderer
import XCTest

final class ShaderPassTests: XCTestCase {
    private static let shaders = """
    shader halves \"\"\"
    LOOM_FILL(halves) { return position.x < u.size.x * 0.5 ? half4(1, 0, 0, 1) : half4(0, 0, 1, 1); }
    \"\"\"
    shader swap \"\"\"
    LOOM_COLOR_EFFECT(swap) { return half4(color.b, color.g, color.r, color.a) * half(loom_arg(u, 0, 1.0)); }
    \"\"\"
    shader mirror \"\"\"
    LOOM_LAYER_EFFECT(mirror) { return layer.sample(float2(u.size.x - position.x, position.y)); }
    \"\"\"
    shader paint \"\"\"
    LOOM_FILL(paint) { return half4(inputs.sample0(position / u.size)); }
    \"\"\"
    shader nothing \"\"\"
    LOOM_FILL(nothing) { return half4(0); }
    \"\"\"
    shader ember \"\"\"
    LOOM_FILL(ember) { return half4(1, 0, 0, 1); }
    \"\"\"
    """

    func testOnlyNewPixelsChangeTheStampOfAnImage() throws {
        let id = loom_image_create()
        defer { loom_image_close(id) }
        XCTAssertEqual(loom_image_stamp(id), 0)
        XCTAssertTrue(loom_image_show(id, 1, 1, [255, 102, 0, 255], 4))
        let first = loom_image_stamp(id)
        XCTAssertTrue(loom_image_show(id, 1, 1, [255, 102, 0, 255], 4))
        XCTAssertEqual(loom_image_stamp(id), first)
        XCTAssertTrue(loom_image_show(id, 1, 1, [0, 102, 0, 255], 4))
        XCTAssertNotEqual(loom_image_stamp(id), first)
    }

    private func shot(_ view: String, images: Images? = nil, keeping kept: URL? = nil) throws -> [UInt8] {
        let size = CGSize(width: 40, height: 20), document = try LoomCompiler.compile(Self.shaders + "\n" + view, trust: .app)
        let screen = try Screen(document: document, title: "", size: size, state: [:], images: images)
        let file = kept ?? FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".png")
        defer { if kept == nil { try? FileManager.default.removeItem(at: file) } }
        XCTAssertTrue(try Desktop.run(screen, Options(["pass.loom", "--scale", "1", "--wait", "0.2", "--shot", file.path])))
        return try DocumentShaderTests.unpacked(Data(contentsOf: file), 40, 20)
    }

    func testAnImageFileIsReadIntoATexture() throws {
        let folder = try temporaryFolder()
        _ = try shot("MetalView(\"halves\").frame(width: 40, height: 20)", keeping: folder.appendingPathComponent("art.png"))
        let list = folder.appendingPathComponent("media.json")
        try Data(#"{"art": "art.png"}"#.utf8).write(to: list)
        for passes in ["", ", passes: [[\"shader\": \"mirror\"], [\"shader\": \"mirror\"]]"] {
            let shown = try shot("MetalView(\"paint\", textures: [[\"asset\": \"art\"]]\(passes)).frame(width: 40, height: 20)", images: Images(icons: nil, media: list))
            XCTAssertEqual([color(shown, 4), color(shown, 35)], [[255, 0, 0], [0, 0, 255]], passes)
        }
    }

    private func color(_ shown: [UInt8], _ x: Int) -> [UInt8] { Array(shown[(10 * 40 + x) * 4..<(10 * 40 + x) * 4 + 3]) }

    func testATurnedViewThatCannotBlendLeavesThePassesOut() throws {
        func card(_ turn: String) -> String {
            """
            ZStack {
                Rect().fill("#0000FF").fillWidth().fillHeight()
                ZStack { MetalView("nothing", passes: [["shader": "ember"]]).fillWidth().fillHeight() }.fillWidth().fillHeight().blend("plusL")
            }.frame(width: 40, height: 20)\(turn)
            """
        }
        XCTAssertEqual(color(try shot(card("")), 20), [255, 0, 255])
        let leaf = "ZStack { Rect().fill(\"#0000FF\").fillWidth().fillHeight() MetalView(\"nothing\", passes: [[\"shader\": \"ember\"]]).fillWidth().fillHeight().blend(\"plusL\") }"
        XCTAssertEqual(color(try shot(leaf + ".frame(width: 40, height: 20)"), 20), [255, 0, 255])
        XCTAssertEqual(color(try shot(card(".rotation(20)")), 20), [255, 0, 255])
    }

    func testPassesAreOnTheScreen() throws {
        let plain = try shot("MetalView(\"halves\").frame(width: 40, height: 20)")
        XCTAssertEqual([color(plain, 2), color(plain, 19), color(plain, 37)], [[255, 0, 0], [255, 0, 0], [0, 0, 255]])
        let swapped = try shot("MetalView(\"halves\", passes: [[\"shader\": \"swap\"]]).frame(width: 40, height: 20)")
        XCTAssertEqual([color(swapped, 2), color(swapped, 37)], [[0, 0, 255], [255, 0, 0]])
        for passes in ["[[\"blur\": 3, \"edge\": \"extend\"]]", "[[\"shader\": \"mirror\"], [\"blur\": 3, \"edge\": \"extend\"], [\"shader\": \"mirror\"]]"] {
            let soft = try shot("MetalView(\"halves\", passes: \(passes)).frame(width: 40, height: 20)")
            XCTAssertEqual(color(soft, 2), [255, 0, 0], passes)
            XCTAssertTrue((110...150).contains(color(soft, 19)[0]) && (105...145).contains(color(soft, 19)[2]), "\(passes) \(color(soft, 19))")
        }
        for (width, height) in [(1.0, 1.0), (0.5, 20), (40, 0.5)] {
            _ = try shot("MetalView(\"halves\", passes: [[\"blur\": 100], [\"shader\": \"mirror\", \"scale\": 0.125], [\"blur\": [0, 5]]]).frame(width: \(width), height: \(height))")
        }
    }
}
