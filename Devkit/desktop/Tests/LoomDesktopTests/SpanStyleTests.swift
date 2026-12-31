@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class SpanStyleTests: DesktopTextTestCase {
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

    private func box(in picture: TestPNG.Picture, matching: (Int, Int, Int) -> Bool) -> CGRect? {
        var minX = picture.width, maxX = -1, minY = picture.height, maxY = -1
        for y in 0..<picture.height {
            for x in 0..<picture.width {
                let c = picture.rgb(x, y)
                if matching(c.r, c.g, c.b) {
                    minX = min(minX, x); maxX = max(maxX, x)
                    minY = min(minY, y); maxY = max(maxY, y)
                }
            }
        }
        return maxX >= minX ? CGRect(x: minX, y: minY, width: maxX - minX + 1, height: maxY - minY + 1) : nil
    }

    private func solid(_ pixel: [UInt8], width: Int, height: Int) -> ([UInt8], Int, Double) {
        (Array(repeating: pixel, count: width * height).flatMap { $0 }, width, 1)
    }

    func testAPictureKeepsItsOwnSizeAndAnEmojiFillsItsPlace() throws {
        let folder = try temporaryFolder()
        let page = folder.appendingPathComponent("page.loom"), shot = folder.appendingPathComponent("shot.png")
        try "Text { Span(\"#\").image(\"badge\"); Span(\"🙂\").emoji(\"smile\"); Span(\"🙂\").emoji(\"tall\") }.font(size: 16)".write(to: page, atomically: true, encoding: .utf8)
        let options = try Options([page.path, "--scale", "1", "--shot", shot.path])
        let screen = try Screen(options)
        screen.images.wear(icons: nil, pictures: { name in
            switch name {
            case "badge": return self.solid([0, 0, 255, 255], width: 80, height: 60)
            case "smile": return self.solid([0, 255, 0, 255], width: 80, height: 60)
            case "tall": return self.solid([255, 0, 255, 255], width: 20, height: 40)
            default: return nil
            }
        })
        XCTAssertTrue(try Desktop.run(screen, options))
        let png = try XCTUnwrap(TestPNG.decode(Data(contentsOf: shot)))
        let badge = try XCTUnwrap(box(in: png, matching: { $0 > 200 && $1 < 40 && $2 < 40 }))
        let smile = try XCTUnwrap(box(in: png, matching: { $0 < 40 && $1 > 200 && $2 < 40 }))
        let tall = try XCTUnwrap(box(in: png, matching: { $0 > 200 && $1 < 40 && $2 > 200 }))
        XCTAssertEqual(badge.size, CGSize(width: 80, height: 60))
        XCTAssertEqual(badge.minX, smile.minX - 78, accuracy: 2)
        XCTAssertEqual(badge.midY, smile.midY + 1, accuracy: 2)
        let face = screen.type.palette.face(FontSpec(size: 16)), metrics = screen.type.shaper.metrics(face)
        let advance = screen.type.shaper.width(of: "🙂", style: screen.type.shaper.style(face))
        let place = LoomInlineMediaFrame.rect(from: 80, to: 80 + CGFloat(advance), ascent: CGFloat(metrics.ascent), descent: CGFloat(metrics.descent)).size
        XCTAssertEqual(Double(smile.width), Double(place.width), accuracy: 2)
        XCTAssertEqual(Double(smile.height), Double(place.height), accuracy: 2)
        XCTAssertEqual(Double(tall.width), Double(place.width), accuracy: 2)
        XCTAssertEqual(Double(tall.height), Double(place.height), accuracy: 2)
    }

    func testWordsAfterACustomEmojiStandWhereTheyStandAfterItsCharacter() throws {
        func width(_ spans: String) throws -> CGFloat {
            let screen = try Screen(document: LoomCompiler.compile("VStack { Text { \(spans) } }"), title: "", size: CGSize(width: 300, height: 100), state: [:])
            screen.frame(CGSize(width: 300, height: 100), scale: 1, time: 0)
            var found: Element?
            screen.change(0) { $0.root.forEachDescendant { if $0.kind == .text { found = $0 } } }
            let label = try XCTUnwrap(found), width = screen.type.measureText(label, maxWidth: .infinity).width
            XCTAssertEqual(label.frame.width, width, accuracy: 1)
            return width
        }
        for (placeholder, look) in [("🙂", ""), ("🤡", ".fontSize(24)"), ("👩‍👩‍👧", ".fontSize(9)"), ("#", ".fontWeight(.bold)"), ("🙂", ".kerning(3)")] {
            let plain = try width("Span(\"a\"); Span(\"\(placeholder)\")\(look); Span(\" b\")")
            XCTAssertEqual(try width("Span(\"a\"); Span(\"\(placeholder)\")\(look).emoji(\"5\"); Span(\" b\")"), plain, accuracy: 1, placeholder + look)
            XCTAssertEqual(try width("Span(\"a\"); Span(\"\(placeholder)\")\(look).image(\"missing\"); Span(\" b\")"), plain, accuracy: 1, placeholder + look)
        }
    }

    func testACutLineShowsOnlyTheEmojiThatIsLeft() throws {
        func shown(_ mode: String) throws -> [String: CGRect] {
            let size = CGSize(width: 90, height: 60)
            let screen = try Screen(document: LoomCompiler.compile("""
            VStack(alignment: .leading) {
                Text { Span("🙂").emoji("first"); Span("a long line of words"); Span("🙂").emoji("last") }.lineLimit(1).truncation(.\(mode)).frame(width: 90)
            }
            """), title: "", size: size, state: [:])
            screen.images.wear(icons: nil, pictures: { name in
                switch name {
                case "first": return self.solid([0, 0, 255, 255], width: 20, height: 20)
                case "last": return self.solid([0, 255, 0, 255], width: 20, height: 20)
                default: return nil
                }
            })
            let png = try XCTUnwrap(TestPNG.decode(paintedData(size) { _ in screen.frame(size, scale: 1, time: 0) }))
            var frames: [String: CGRect] = [:]
            if let first = box(in: png, matching: { $0 > 200 && $1 < 40 && $2 < 40 }) { frames["first"] = first }
            if let last = box(in: png, matching: { $0 < 40 && $1 > 200 && $2 < 40 }) { frames["last"] = last }
            return frames
        }
        XCTAssertEqual(try shown("tail").keys.sorted(), ["first"])
        XCTAssertEqual(try shown("head").keys.sorted(), ["last"])
        XCTAssertEqual(try shown("middle").keys.sorted(), ["first", "last"])
        XCTAssertLessThan(try XCTUnwrap(shown("middle")["first"]).maxX, try XCTUnwrap(shown("middle")["last"]).minX)
    }

    func testALargeEmojiFillsTheHeightOfItsLine() throws {
        let size = CGSize(width: 200, height: 80)
        let screen = try Screen(document: LoomCompiler.compile("VStack { Text { Span(\"a \"); Span(\"🙂\").emoji(\"5\").fontSize(30) }.font(size: 13) }"), title: "", size: size, state: [:])
        screen.images.wear(icons: nil, pictures: { $0 == "5" ? self.solid([0, 0, 255, 255], width: 40, height: 40) : nil })
        let png = try XCTUnwrap(TestPNG.decode(paintedData(size) { _ in screen.frame(size, scale: 1, time: 0) }))
        let frame = try XCTUnwrap(box(in: png, matching: { $0 > 200 && $1 < 40 && $2 < 40 }))
        XCTAssertGreaterThan(frame.height, 30)
    }

    func testADesignWinsOverMonospaced() throws {
        func family(_ style: String) throws -> String { try XCTUnwrap(faces("Text(\"1.5x\")\(style)").first).family }
        XCTAssertEqual(try family(".font(size: 13, weight: .semibold, design: .rounded).monospaced()"), Palette.rounded)
        XCTAssertEqual(try family(".font(size: 13, design: .serif).monospaced()"), Palette.serif)
        XCTAssertEqual(try family(".font(size: 13).monospaced()"), Palette.monospaced)
        XCTAssertEqual(try family(".font(size: 13, design: .monospaced)"), Palette.monospaced)
    }
}
