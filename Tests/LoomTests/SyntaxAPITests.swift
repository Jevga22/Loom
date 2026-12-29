import XCTest
@testable import LoomCompiler

final class SyntaxAPITests: XCTestCase {
    func testPartialLexingKeepsLineNumbers() throws {
        let source = "state total = 0\nstate q = \"open\nstate rows = [] from db.rows()"
        let tokens = try XCTUnwrap(CompilerReply.request(["operation": "syntax", "source": source]).tokens)
        XCTAssertEqual(Set(tokens.map { $0.start[0] }), [1, 2, 3])
    }

    func testStringTokenKindsKeepEscapesAndLiteralInterpolationMarkers() {
        let cases: [(String, LoomToken.Kind)] = [
            (#""🌙 é \\(name)""#, .string),
            (#""🌙 \(name)""#, .interpolation),
            ("\"a\u{1}b\"", .interpolation),
            ("\"a\u{1}name\u{2}b\"", .interpolation),
            ("\"a\u{2}b\"", .string),
            ("\"\"\"a\u{1}name\u{2}b\"\"\"", .string),
            ("50%", .string)
        ]
        for (source, kind) in cases {
            let tokens = LoomSyntax.tokens(source)
            XCTAssertEqual(tokens.map(\.kind), [kind], source)
            XCTAssertEqual(tokens.map(\.range), [NSRange(location: 0, length: source.utf16.count)], source)
        }
    }

    func testRecoveredInterpolationsKeepTheirUTF16Ranges() {
        for newline in ["\n", "\r\n"] {
            let first = "\"🌙\" ¿" + newline
            let second = #""\(n)" // tail"# + newline
            let tokens = LoomSyntax.tokens(first + second + "\"\u{1}\"")
            let start = first.utf16.count
            XCTAssertEqual(tokens.map(\.kind), [.string, .interpolation, .comment, .interpolation])
            XCTAssertEqual(tokens.map(\.range), [
                NSRange(location: 0, length: 4), NSRange(location: start, length: 6),
                NSRange(location: start + 7, length: 7), NSRange(location: start + second.utf16.count, length: 3)
            ])
        }
    }

    func testCombiningMarkRightAfterAnInterpolationKeepsTheStringClosed() {
        XCTAssertNoThrow(try LoomCompiler.compile("VStack { Text(\"\\(1)\u{301}\") }"))
    }

    func testUnfinishedBlockCommentConsumesItsFinalGrapheme() throws {
        let prefix = #"Text("draft") "#
        let expected = try LoomCompiler.compile(prefix).encoded()
        for tail in ["/*", "/*x", "/*note 1", "/*}", "/**", "/*👩🏽‍💻", "/*e\u{301}", "/*\r\n"] {
            let source = prefix + tail
            let comment = try XCTUnwrap(LoomSyntax.tokens(source).last)
            XCTAssertEqual(comment.kind, .comment, tail)
            XCTAssertEqual(comment.range, NSRange(location: prefix.utf16.count, length: tail.utf16.count), tail)
            XCTAssertEqual(try LoomCompiler.compile(source).encoded(), expected, tail)
        }
    }

    func testComponentsParsesDeclarationsAndParameters() {
        let source = """
        component Header
        component Card(title, subtitle = "none", count: Int = 0) {
            VStack { Text(title) }
        }
        component Empty() {
            Spacer()
        }
        component   Spaced_Name2   (  first : String ,  second = 1 , , = ignored , : alsoIgnored , third ) {
            Text(first)
        }
        component Multiline
        (
            alpha,
            beta = 2
        ) {
            Text(alpha)
        }
        """

        XCTAssertEqual(LoomSyntax.components(source), [
            LoomComponentInfo(name: "Header", parameters: []),
            LoomComponentInfo(name: "Card", parameters: ["title", "subtitle", "count"]),
            LoomComponentInfo(name: "Empty", parameters: []),
            LoomComponentInfo(name: "Spaced_Name2", parameters: ["first", "second", "third"]),
            LoomComponentInfo(name: "Multiline", parameters: ["\n    alpha", "\n    beta"])
        ])
    }

    func testComponentsEdgeCases() {
        let source = """
        component BackToBack(x) component Second(y = 1)
        component _LeadingUnderscore(a: String = "x,y")
        component 1Invalid(a)
        mycomponent Prefixed(p)
        component Café1(ok)
        component UnclosedAtEOF(a, b
        """

        XCTAssertEqual(LoomSyntax.components(source), [
            LoomComponentInfo(name: "BackToBack", parameters: ["x"]),
            LoomComponentInfo(name: "Second", parameters: ["y"]),
            LoomComponentInfo(name: "_LeadingUnderscore", parameters: ["a", "y\""]),
            LoomComponentInfo(name: "Prefixed", parameters: ["p"]),
            LoomComponentInfo(name: "Café1", parameters: ["ok"]),
            LoomComponentInfo(name: "UnclosedAtEOF", parameters: [])
        ])

        XCTAssertEqual(LoomSyntax.components("component\nmycomponent Prefixed(p)"), [
            LoomComponentInfo(name: "mycomponent", parameters: [])
        ])
        XCTAssertEqual(LoomSyntax.components("component Span(a, b\ncomponent Inner(x)"), [
            LoomComponentInfo(name: "Span", parameters: ["a", "b\ncomponent Inner(x"])
        ])
        XCTAssertEqual(LoomSyntax.components(""), [])
        XCTAssertEqual(LoomSyntax.components("Text(\"component\")"), [])
        XCTAssertEqual(LoomSyntax.components("component\tTabbed\t(\ta\t=\t1\t)"), [
            LoomComponentInfo(name: "Tabbed", parameters: ["a"])
        ])
        XCTAssertEqual(LoomSyntax.components("component NextLine\n\n(a, b)"), [
            LoomComponentInfo(name: "NextLine", parameters: ["a", "b"])
        ])
        XCTAssertEqual(LoomSyntax.components("component LeadingSep(=bar,:baz, :skip,===, = skip2)"), [
            LoomComponentInfo(name: "LeadingSep", parameters: ["bar", "baz"])
        ])
        XCTAssertEqual(LoomSyntax.components("component Unclosed( component After"), [
            LoomComponentInfo(name: "Unclosed", parameters: []),
            LoomComponentInfo(name: "After", parameters: [])
        ])
    }

    func testComponentsSkipCommentsAndStrings() {
        let source = "// component Old(name)\n/* component Retired(old) */\n" + """
        component Chat(name) {
            Text("Pick a component first")
            Text(\"\"\"
            component Quoted(text)
            \"\"\")
        }
        """

        XCTAssertEqual(LoomSyntax.components(source), [LoomComponentInfo(name: "Chat", parameters: ["name"])])
    }

    func testDiagnosticRangesMatchCompilerLocationsAcrossLineEndings() throws {
        let lines = ["VStack {", #"  Text("👩🏽‍💻")"#, "  Text(unknownValue)", "}"]
        let mixed = "\(lines[0])\n\(lines[1])\r\n\(lines[2])\n\(lines[3])"
        let sources = [lines.joined(separator: "\n"), lines.joined(separator: "\r\n"), mixed]
        for source in sources {
            let diagnostic = try XCTUnwrap(LoomSyntax.diagnose(source, prelude: nil, trust: .user))
            XCTAssertEqual(diagnostic.line, 3)
            XCTAssertEqual(diagnostic.column, 8)
            XCTAssertEqual(diagnostic.range, (source as NSString).range(of: "unknownValue"))
        }
        XCTAssertEqual(LoomSyntax.range("one\r\ntwo", line: 1, column: 99), NSRange(location: 3, length: 1))
    }

    func testRangeComputesUTF16OffsetsAndWordLength() {
        let source = "VStack {\n  Text(\"😀\", value123)\n}"
        XCTAssertEqual(LoomSyntax.range(source, line: 0, column: 1), NSRange(location: 0, length: 0))
        XCTAssertEqual(LoomSyntax.range(source, line: 1, column: 1), NSRange(location: 0, length: 6))
        XCTAssertEqual(LoomSyntax.range(source, line: 2, column: 3), NSRange(location: 11, length: 4))
        XCTAssertEqual(LoomSyntax.range(source, line: 2, column: 13), NSRange(location: 22, length: 8))
        XCTAssertEqual(LoomSyntax.range(source, line: 2, column: 99), NSRange(location: 31, length: 1))
    }

    func testDiagnosticsFindNamesAfterStringsThatBeginWithAModifier() throws {
        for line in [#"Text(join(["🏻", "🏼", "🏽"], missing))"#, "Text(\"\\(1)\u{FE0F}\u{20E3}\").id(missing)"] {
            let source = "VStack {\n\(line)\n}"
            let diagnostic = try XCTUnwrap(LoomSyntax.diagnose(source, prelude: nil))
            let expected = (source as NSString).range(of: "missing")
            XCTAssertEqual(diagnostic.range, expected, line)
            XCTAssertEqual(LoomSyntax.diagnosticRanges(source, locations: [(1, 1), (diagnostic.line, diagnostic.column)]).last, expected, line)
            let excerpt = try XCTUnwrap(CompileError.excerpt(source, line: diagnostic.line, column: diagnostic.column))
            XCTAssertEqual(excerpt, "2 | \(line)\n  | " + String(repeating: " ", count: diagnostic.column - 1) + "^", line)
        }
    }

    func testDiagnosticsSelectCompleteIdentifiersAndUnexpectedGraphemes() throws {
        let values = ["missing_total", "_total", "@total", "cafe\u{301}_3", "🤔", "👩🏽‍💻", "value123"]
        for value in values {
            let source = "VStack {\r\n  Text(\"é👩🏽‍💻\"); Text(\(value))\r\n}"
            let diagnostic = try XCTUnwrap(LoomSyntax.diagnose(source, prelude: nil))
            XCTAssertEqual(diagnostic.line, 2)
            let expected = (source as NSString).range(of: value, options: .backwards)
            XCTAssertEqual(diagnostic.range, expected, value)
            XCTAssertEqual(LoomSyntax.diagnosticRanges(source, locations: [(1, 1), (diagnostic.line, diagnostic.column)]), [
                NSRange(location: 0, length: 6), expected,
            ], value)
        }
    }
}
