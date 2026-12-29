import XCTest
@testable import LoomCore

final class MarkdownMarksTests: XCTestCase {
    private func shown(_ source: String) -> String {
        let rich = LoomRichMarkdown.parse(source)
        let units = Array(rich.string.utf16)
        return rich.runs.map { run in
            let text = String(decoding: units[run.location..<(run.location + run.length)], as: UTF16.self)
            let styles = [(run.weight == "bold", "b"), (run.italic, "i"), (run.strike, "s"), (run.spoiler, "h"), (run.code, "c")].filter(\.0).map(\.1).joined()
            let link = run.link.map { "->" + $0 } ?? ""
            return styles.isEmpty && link.isEmpty ? text : "{\(styles)\(link)|\(text)}"
        }.joined()
    }

    private func check(_ cases: [(String, String)], file: StaticString = #filePath, line: UInt = #line) {
        for (source, expected) in cases { XCTAssertEqual(shown(source), expected, source, file: file, line: line) }
    }

    func testStarsCloseTheNearestFittingMark() {
        check([
            ("*one **two *three* four** five*", "{i|one }{bi|two three four}{i| five}"),
            ("***both***", "{bi|both}"),
            ("***bold** italic*", "{bi|bold}{i| italic}"),
            ("***italic* bold**", "{bi|italic}{b| bold}"),
            ("****twice****", "{b|twice}"),
            ("*one**", "{i|one}*"),
            ("**one*", "*{i|one}"),
            ("*open **bold**", "*open {b|bold}"),
            ("2 * 3 * 5", "2 * 3 * 5"),
            ("**a** b **c", "{b|a} b **c")
        ])
    }

    func testALinkLeavesItsTitleOut() {
        for (source, target) in [
            (#"[a](https://example.com "Title")"#, "https://example.com"),
            (#"[a](https://example.com 'It is "it"')"#, "https://example.com"),
            ("[a](https://example.com (Title))", "https://example.com"),
            (#"[a](https://example.com/b_(c) "Title (d)")"#, "https://example.com/b_(c)"),
            (#"[a](https://example.com "say \"hi\"")"#, "https://example.com"),
            ("[a](\n  https://example.com\n  \"Title\"\n)", "https://example.com"),
            ("[a](<https://example.com/b c>)", "https://example.com/b c"),
            (#"[a](<https://example.com/b)c> "Title")"#, "https://example.com/b)c"),
            ("[a](<>)", ""),
            ("[a]()", "")
        ] {
            for links in [LoomMarkdown.parse(source + "!").links, LoomRichMarkdown.parse(source + "!").links] {
                XCTAssertEqual(links.map(\.target), [target], source)
                XCTAssertEqual(links.map(\.range), [NSRange(location: 0, length: 1)], source)
            }
            XCTAssertEqual(LoomRichMarkdown.parse(source + "!").string, "a!", source)
        }
    }
}
