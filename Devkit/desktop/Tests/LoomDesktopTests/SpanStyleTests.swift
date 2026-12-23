@testable import LoomDesktop
import LoomCompiler
import LoomCore
import XCTest

final class SpanStyleTests: XCTestCase {
    private func faces(_ text: String) throws -> [Face] {
        let size = CGSize(width: 300, height: 100)
        let screen = try Screen(document: LoomCompiler.compile("VStack { \(text) }"), title: "", size: size, state: [:])
        screen.frame(size, scale: 1, time: 0)
        var found: Element?
        screen.change(0) { $0.root.forEachDescendant { if $0.kind == .text { found = $0 } } }
        return screen.type.content(try XCTUnwrap(found)).spans.map(\.face)
    }

    func testAStyleTheThemeDoesNotKnowIsIgnored() throws {
        let faces = try faces("""
        Text(spans: [["text": "a"], ["text": "b", "style": "hostTitle"], ["text": "c", "style": "hostTitle", "weight": "bold"], ["text": "d", "style": "caption"]]).font(size: 24, weight: .medium)
        """)
        XCTAssertEqual(faces.map(\.size), [24, 24, 24, 11])
        XCTAssertEqual(faces.map(\.weight), ["medium", "medium", "bold", "regular"].map(Palette.weight))
    }

    func testCodeIsOnePointSmallerThanItsText() throws {
        let faces = try faces("Text(\"Run `npm i` now\").markdown(.rich).font(size: 20)")
        XCTAssertEqual(faces.map(\.size), [20, 19, 20])
        XCTAssertEqual(faces.map(\.family), [Palette.system, Palette.monospaced, Palette.system])
        XCTAssertEqual(try self.faces("Text { Span(\"a\").code(); Span(\"b\").code().fontSize(9); Span(\"c\").monospaced() }").map(\.size), [12, 9, 13])
    }

    func testAPictureKeepsItsOwnSizeAndAnEmojiFillsItsPlace() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let page = folder.appendingPathComponent("page.loom"), media = folder.appendingPathComponent("media.json")
        try "Text { Span(\"#\").image(\"badge\"); Span(\"#\").emoji(\"smile\"); Span(\"#\").emoji(\"tall\") }.font(size: 16)".write(to: page, atomically: true, encoding: .utf8)
        try "{\"badge\": \"badge.png\", \"smile\": \"smile.png\", \"tall\": \"tall.png\"}".write(to: media, atomically: true, encoding: .utf8)
        let options = try Options([page.path, "--media", media.path, "--shot", folder.appendingPathComponent("shot.png").path])
        let screen = try Screen(options)
        for name in ["badge", "smile"] { _ = screen.images.picture(name) }
        let tall = screen.images.picture("tall")
        screen.images.probe = { (1, $0 == tall ? CGSize(width: 20, height: 40) : CGSize(width: 80, height: 60)) }
        var pictures: [String: CGRect] = [:]
        screen.draw { name, _, rect in pictures[name] = rect; return true }
        XCTAssertTrue(try Desktop.run(screen, options))
        XCTAssertEqual(pictures.mapValues(\.size), ["badge": CGSize(width: 80, height: 60), "smile": CGSize(width: 20, height: 20), "tall": CGSize(width: 20, height: 20)])
    }
}
