@testable import LoomDesktop
import LoomCompiler
import LoomGeometry
import XCTest

final class ScrollBendTests: XCTestCase {
    private let width = 160
    private let height = 100

    private func block(_ color: String, _ points: Int) -> String {
        "Rect().fill(\"\(color)\").frame(width: \(width), height: \(points))"
    }

    private func shot(
        _ modifier: String,
        scroll: String = "ScrollView",
        viewport: Int = 72,
        cover: Range<Int>? = nil,
        shadow: Bool = false,
        empty: Bool = false
    ) throws -> Data {
        let rows = (0 ..< 20).map { block($0.isMultiple(of: 2) ? "red" : "blue", 8) }.joined(separator: " ")
        let content = "VStack(spacing: 0) { \(rows) }" + (shadow ? ".shadow(radius: 3)" : "")
        let view = empty
            ? block("clear", viewport)
            : "\(scroll) { \(content) }.frame(width: \(width), height: \(viewport))\(modifier)"
        var body = "VStack(spacing: 0) { \(view) \(block("clear", height - viewport)) }"
        if let cover {
            var layers = [String]()
            if cover.lowerBound > 0 { layers.append(block("clear", cover.lowerBound)) }
            layers.append(block("red", cover.count))
            if cover.upperBound < height { layers.append(block("clear", height - cover.upperBound)) }
            body += " VStack(spacing: 0) { \(layers.joined(separator: " ")) }"
        }
        let document = try LoomCompiler.compile("ZStack { \(body) }.fillWidth().fillHeight()")
        let screen = try Screen(document: document, title: "", size: CGSize(width: width, height: height), state: [:])
        let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".png")
        defer { try? FileManager.default.removeItem(at: file) }
        XCTAssertTrue(try Desktop.run(screen, Options(["bend.loom", "--shot", file.path])))
        return try Data(contentsOf: file)
    }

    func testOnlyTheBottomBandChanges() throws {
        let flat = try shot("")
        let bent = try shot(".bendsBottom()")
        XCTAssertNotEqual(flat, bent)
        XCTAssertEqual(bent, try shot(".bendsBottom()"))
        let layout = LoomScrollBendLayout(size: CGSize(width: width, height: 72))
        let band = Int(layout.clipFrame.maxY) ..< 72
        XCTAssertEqual(try shot("", cover: band), try shot(".bendsBottom()", cover: band))
        XCTAssertNotEqual(try shot("", cover: band), try shot("", cover: band, empty: true))
    }

    func testDisabledHorizontalAndShortScrollViewsStayFlat() throws {
        XCTAssertEqual(try shot(""), try shot(".bendsBottom(false)"))
        let horizontal = "ScrollView(.horizontal)"
        XCTAssertEqual(try shot("", scroll: horizontal), try shot(".bendsBottom()", scroll: horizontal))
        XCTAssertEqual(try shot("", viewport: 12), try shot(".bendsBottom()", viewport: 12))
    }

    func testNothingEscapesBelowTheViewport() throws {
        let cover = 0 ..< 72
        let background = try shot("", cover: cover, empty: true)
        XCTAssertEqual(try shot(".bendsBottom()", cover: cover), background)
        XCTAssertEqual(try shot(".bendsBottom()", cover: cover, shadow: true), background)
    }

    func testAnUnsupportedBandStaysFlat() throws {
        XCTAssertEqual(try shot("", shadow: true), try shot(".bendsBottom()", shadow: true))
    }
}
