import XCTest
@testable import LoomCompiler

final class DocsUTF8LimitTests: XCTestCase {

    func testDocsSearchTreatsTabsAndCRLFAsSeparators() throws {
        let grep = try XCTUnwrap(LoomDocs.search("scroll bottom"))
        let ranked = try XCTUnwrap(LoomDocs.lookup("search scroll bottom"))
        XCTAssertTrue(grep.contains("docs search scroll bottom"))
        XCTAssertEqual(LoomDocs.lookup("grep scroll bottom"), grep)
        for separator in ["\t", "\r\n"] {
            XCTAssertEqual(LoomDocs.search("scroll\(separator)bottom"), grep)
            XCTAssertEqual(LoomDocs.lookup("grep scroll\(separator)bottom"), grep)
            XCTAssertEqual(LoomDocs.lookup("grep\(separator)scroll bottom"), grep)
            XCTAssertEqual(LoomDocs.lookup("search\(separator)scroll\(separator)bottom"), ranked)
        }
    }

    func testEmbeddedGrepResultsFitTheAdvertisedByteLimit() throws {
        let output = try XCTUnwrap(LoomDocs.lookup("grep to"))
        XCTAssertLessThanOrEqual(output.utf8.count, 4000)
        XCTAssertTrue(output.contains("cut at 4000 bytes"))
        XCTAssertGreaterThan(output.split(separator: "\n").count, 20)
    }

    func testLongImageListSurvivesTopicPagesAndSectionIndex() throws {
        let names = (0..<1200).map { "menu.icon.\($0)" } + ["zzlastglyph"]
        let text = LoomDocs.reference(prelude: nil, components: nil, host: .init(images: names))
        var parts: [String] = []
        for number in 1...8 {
            let page = LoomDocs.bounded("reference", text, part: number)
            XCTAssertLessThanOrEqual(page.utf8.count, LoomDocs.topicLimit)
            parts.append(page)
            if !page.contains("loom docs reference \(number + 1)") { break }
        }
        let tokens = parts.flatMap { $0.split { $0 == "," || $0.isWhitespace }.map(String.init) }
        XCTAssertTrue(Set(names).isSubset(of: Set(tokens)))
        let sections = LoomDocs.markdownSections(text, id: "guide", topic: "guide", kind: "repository")
        let index = LoomDocIndex(sections)
        let hit = try XCTUnwrap(index.rank("zzlastglyph", limit: 1).first)
        XCTAssertTrue(hit.section.id.hasPrefix("guide/images"))
        XCTAssertTrue(hit.section.text.contains("zzlastglyph"))
    }

    func testZeroAndExactBudgetsUseTheSwiftClipFastPaths() {
        let emoji = "👩🏽‍💻"
        let width = emoji.utf8.count
        XCTAssertEqual(LoomDocs.clip(emoji, width), emoji)
        XCTAssertEqual(LoomDocs.clip("é", 0), "")
    }

    func testHeadingsThatShareASlugKeepSeparateSections() {
        let text = "Explains one of the steps in enough words to be kept."
        let markdown = "# Guide\n\n" + ["Step", "Step", "Step 2"].map { "## \($0)\n\n\($0) \(text)" }.joined(separator: "\n\n")
        let sections = LoomDocs.markdownSections(markdown, id: "guide", topic: "guide", kind: "topic")
        XCTAssertEqual(sections.map(\.id), ["guide", "guide/step", "guide/step-2", "guide/step-2-2"])
        XCTAssertEqual(LoomDocIndex(sections).sections.count, 4)
    }
}
