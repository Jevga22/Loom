@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class TextInFrameTests: XCTestCase {
    private static let inset = 40

    private func shot(_ body: String, then change: (Screen) -> Void = { _ in }) throws -> Data {
        let source = "state word = \"one\"\nstate on = true\nZStack(alignment: .topLeading) { \(body) }.font(size: 14).color(\"#000000\").padding(\(Self.inset)).fillWidth().fillHeight().background(\"#ffffff\")"
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: CGSize(width: 640, height: 240), state: [:])
        change(screen)
        return try pictureData(screen, ["--scale", "2"])
    }

    private func drawn(_ picture: Data) throws -> CGRect? {
        let picture = try XCTUnwrap(TestPNG.decode(picture))
        var left = Int.max, top = Int.max, right = 0, bottom = 0
        for y in 0..<picture.height {
            for x in 0..<picture.width where picture.rgb(x, y) != (255, 255, 255) {
                (left, right, top, bottom) = (min(left, x), max(right, x + 1), min(top, y), max(bottom, y + 1))
            }
        }
        guard left < right else { return nil }
        let inset = CGFloat(Self.inset)
        return CGRect(x: CGFloat(left) / 2 - inset, y: CGFloat(top) / 2 - inset, width: CGFloat(right - left) / 2, height: CGFloat(bottom - top) / 2)
    }

    func testASelectionIsCutWithItsText() throws {
        let words = "Text(\"one two three four five six\").selectable().id(\"text\").frame(width: 60, height: 16)"
        func selected(_ frame: String) throws -> Data {
            try shot("Text(\"one two three four five six\").selectable().id(\"text\")" + frame) { screen in
                screen.frame(CGSize(width: 640, height: 240), scale: 2, time: 0)
                guard let text = screen.element(withId: "text") else { return XCTFail() }
                screen.painter.selection = TextSelection(text, "one two three four five six", 0..<27)
            }
        }
        let picture = try selected(".frame(width: 60, height: 16)")
        XCTAssertNotEqual(picture, try shot(words))
        XCTAssertLessThanOrEqual(try XCTUnwrap(drawn(picture)).maxY, 19)
        XCTAssertGreaterThan(try XCTUnwrap(drawn(selected(".frame(width: 60)"))).maxY, 19)
    }
}
