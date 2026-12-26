import XCTest
@testable import LoomCore

final class LoomRegexFastPathTests: XCTestCase {
    func testBoundedAndOpenRunsKeepScalarCapturesAndWorkBudget() throws {
        let input = "AЖα:Жb!"
        var parser = LoomRegex.Pattern("^(\\p{L}{2,3}):(\\p{L}+)!$")
        let tree = try XCTUnwrap(parser.expression())
        let plan = try XCTUnwrap(LoomRegex.Program(tree, expandedBytes: parser.expandedBytes, capturedGroups: parser.groupCount).atomSeq)
        for (group, value) in [input, "AЖα", "Жb"].enumerated() {
            var budget = 11
            let result = plan.findMatch(input.utf8, scalars: input.unicodeScalars, from: input.startIndex, group: group, budget: &budget)
            guard case let .matched(_, _, start, end) = result else { return XCTFail() }
            XCTAssertEqual(String(input[start..<end]), value)
            XCTAssertEqual(budget, 1)
        }
        XCTAssertEqual(LoomRegex.findAll("Жαβ! foo! AЖ2 ab3", pattern: "\\p{L}+[0-9]"), ["AЖ2", "ab3"])
        XCTAssertEqual(LoomRegex.findAll("aaaa! Жab1 xyz2", pattern: "[a-z]+[0-9]"), ["ab1", "xyz2"])
    }

    func testAsciiBitsetAndLongFallbackMatchIdentically() {
        let cache = LoomRegex.ProgramCache()
        let urlPattern = "https?://[A-Za-z0-9._~:/?#\\[\\]@!$&'()*+,;=%-]+"
        let plain = String(repeating: "plain chat message without links 42 ", count: 30)
        XCTAssertEqual(LoomRegex.matches(plain, pattern: urlPattern, cache: cache), false)
        XCTAssertEqual(LoomRegex.matches(plain + "https://example.com/a?b=1#c", pattern: urlPattern, cache: cache), true)
        XCTAssertEqual(LoomRegex.matches(plain + "http://t.me/loom", pattern: urlPattern, cache: cache), true)

        let longPattern = String(repeating: "a?", count: 36) + String(repeating: "a", count: 36)
        XCTAssertEqual(LoomRegex.matches(String(repeating: "a", count: 36), pattern: longPattern, cache: cache), true)
        XCTAssertEqual(LoomRegex.matches(String(repeating: "a", count: 35), pattern: longPattern, cache: cache), false)
    }

    func testRequiredByteAndEmailExtractGroups() {
        let cache = LoomRegex.ProgramCache()
        let emailPattern = "([A-Za-z0-9._%+-]+)@([A-Za-z0-9.-]+\\.[A-Za-z]{2,})"
        let text = "contact support.team_01@telegram-loom.org for release notes"
        XCTAssertEqual(LoomRegex.extract(text, pattern: emailPattern, group: 0, cache: cache), "support.team_01@telegram-loom.org")
        XCTAssertEqual(LoomRegex.extract(text, pattern: emailPattern, group: 1, cache: cache), "support.team_01")
        XCTAssertEqual(LoomRegex.extract(text, pattern: emailPattern, group: 2, cache: cache), "telegram-loom.org")
        XCTAssertNil(LoomRegex.extract(text, pattern: emailPattern, group: 3, cache: cache))
        XCTAssertNil(LoomRegex.extract("no at sign anywhere in this string", pattern: emailPattern, group: 1, cache: cache))
        XCTAssertNil(LoomRegex.extract("@missing-local.org and local@nodot", pattern: emailPattern, group: 1, cache: cache))
    }

    func testMentionFindAllAndCountedBounds() {
        let cache = LoomRegex.ProgramCache()
        let pattern = "@[A-Za-z0-9_]{3,8}"
        let text = "@ab @abc @abcdefgh @abcdefghi x@valid123 @ok_1"
        XCTAssertEqual(LoomRegex.findAll(text, pattern: pattern, limit: 32, group: 0, cache: cache), ["@abc", "@abcdefgh", "@abcdefgh", "@valid123", "@ok_1"])
        XCTAssertEqual(LoomRegex.findAll(text, pattern: pattern, limit: 2, group: 0, cache: cache), ["@abc", "@abcdefgh"])
        XCTAssertEqual(LoomRegex.findAll(text, pattern: pattern, limit: 1, group: 0, firstMatchOnly: true, cache: cache), ["@abc"])
        XCTAssertEqual(LoomRegex.findAll("no mentions", pattern: pattern, limit: 8, group: 0, cache: cache), [])
    }

    func testLiteralPrefixAndAlternationAndWordBoundaries() {
        let cache = LoomRegex.ProgramCache()
        let tmeText = String(repeating: "updates ", count: 20) + "t.me/telegram_dev and t.me/loom_1"
        XCTAssertEqual(LoomRegex.findAll(tmeText, pattern: "t\\.me/[A-Za-z0-9_]+", limit: 8, cache: cache), ["t.me/telegram_dev", "t.me/loom_1"])

        let altPattern = "(alpha|beta|gamma|delta|epsilon)[0-9]{2,4}"
        XCTAssertEqual(LoomRegex.matches(String(repeating: "lorem ipsum ", count: 25), pattern: altPattern, cache: cache), false)
        XCTAssertEqual(LoomRegex.matches("prefix gamma42 suffix", pattern: altPattern, cache: cache), true)
        XCTAssertEqual(LoomRegex.matches("prefix gamma4 suffix", pattern: altPattern, cache: cache), false)

        let wordPattern = "\\b(telegram|loom|swift)\\b"
        XCTAssertEqual(LoomRegex.matches("telegraph looming swifter", pattern: wordPattern, cache: cache), false)
        XCTAssertEqual(LoomRegex.matches("telegraph loom! swifter", pattern: wordPattern, cache: cache), true)
        XCTAssertEqual(LoomRegex.matches("слово loom слово", pattern: wordPattern, cache: cache), true)
        XCTAssertEqual(LoomRegex.matches("аloomб", pattern: wordPattern, cache: cache), true)
        XCTAssertEqual(LoomRegex.matches("aloomb", pattern: "\\B(loom)\\B", cache: cache), true)
        XCTAssertEqual(LoomRegex.matches("loom", pattern: "\\B(loom)\\B", cache: cache), false)
    }

    func testAnchoredSemverAndTextFilter() {
        let cache = LoomRegex.ProgramCache()
        let semver = "^[0-9]+\\.[0-9]+\\.[0-9]+$"
        XCTAssertEqual(LoomRegex.matches("12.34.567", pattern: semver, cache: cache), true)
        XCTAssertEqual(LoomRegex.matches("12.34.567\n", pattern: semver, cache: cache), false)
        XCTAssertEqual(LoomRegex.matches("v12.34.567", pattern: semver, cache: cache), false)
        XCTAssertEqual(LoomRegex.matches("12.34.a", pattern: semver, cache: cache), false)
        XCTAssertEqual(LoomRegex.matches("", pattern: "^$", cache: cache), true)
        XCTAssertEqual(LoomRegex.matches("a", pattern: "^$", cache: cache), false)

        guard let digits = LoomRegex.filter("[0-9]+") else {
            return XCTFail("filter compilation failed")
        }
        XCTAssertTrue(LoomRegex.matches("123456", program: digits))
        XCTAssertFalse(LoomRegex.matches("123a56", program: digits))
        XCTAssertTrue(LoomRegex.matches("", program: digits))
        XCTAssertFalse(LoomRegex.matches("12\n34", program: digits))
    }

    func testUnicodeHashtagsCombiningMarksAndCyrillicCounted() {
        let cache = LoomRegex.ProgramCache()
        let hashtagText = "Привет #телеграм и #loom_2026 🚀 #cafe\u{0301} #ok"
        XCTAssertEqual(LoomRegex.findAll(hashtagText, pattern: "#[\\p{L}\\p{N}_]+", limit: 16, cache: cache), ["#телеграм", "#loom_2026", "#cafe", "#ok"])
        XCTAssertEqual(LoomRegex.findAll(hashtagText, pattern: "#[\\p{L}\\p{M}\\p{N}_]+", limit: 16, cache: cache), ["#телеграм", "#loom_2026", "#cafe\u{0301}", "#ok"])

        let cyrText = "привет-123 тест-45 мир-9 я-99 длинноеслово-12"
        XCTAssertEqual(LoomRegex.findAll(cyrText, pattern: "[а-яА-Я]{3,8}-[0-9]{2,4}", limit: 16, cache: cache), ["привет-123", "тест-45", "ноеслово-12"])
        XCTAssertEqual(LoomRegex.matches("😀a😀b", pattern: "😀[ab]", cache: cache), true)
    }

    func testNullableRepetitionsLimitsAndCost() {
        let cache = LoomRegex.ProgramCache()
        XCTAssertEqual(LoomRegex.matches("aaaa", pattern: "(a*)*", cache: cache), true)
        XCTAssertEqual(LoomRegex.findAll("ab", pattern: "a*", limit: 8, cache: cache), ["a", "", ""])
        XCTAssertEqual(LoomRegex.matches("aaab", pattern: "(a+)+b", cache: cache), true)
        XCTAssertNil(LoomRegex.matches(String(repeating: "a", count: 4097), pattern: "a", cache: cache))
        XCTAssertEqual(LoomRegex.matches(String(repeating: "a", count: 4096), pattern: "a", cache: cache), true)
        XCTAssertNil(LoomRegex.matches("abc", pattern: String(repeating: "a", count: 129), cache: cache))
        XCTAssertEqual(LoomRegex.evaluationCost(inputBytes: 4097, pattern: "a"), 0)
        XCTAssertEqual(LoomRegex.evaluationCost(inputBytes: 4096, pattern: "a{64}"), 0)
        XCTAssertGreaterThan(LoomRegex.evaluationCost(inputBytes: 10, pattern: "a{1,3}"), 0)
    }

    func testNullableBridgeAndAdversarialLinearBounds() {
        let cache = LoomRegex.ProgramCache()
        XCTAssertEqual(LoomRegex.matches("123", pattern: "^\\d+\\.?\\d+$", cache: cache), true)
        XCTAssertEqual(LoomRegex.matches("aa", pattern: "a+b?a", cache: cache), true)
        XCTAssertEqual(LoomRegex.matches("aa", pattern: "^a+b*a$", cache: cache), true)
        XCTAssertEqual(LoomRegex.matches("hello", pattern: "^\\w+-?\\w+$", cache: cache), true)
        XCTAssertEqual(LoomRegex.matches("helloworld", pattern: "^[a-z]+\\s*[a-z]+$", cache: cache), true)
        XCTAssertEqual(LoomRegex.extract("ab", pattern: "([a-z]+),?([a-z]+)", group: 1, cache: cache), "a")
        XCTAssertEqual(LoomRegex.extract("ab", pattern: "([a-z]+),?([a-z]+)", group: 2, cache: cache), "b")
        XCTAssertEqual(LoomRegex.extract("a", pattern: "(^)a", group: 1, cache: cache), "")
        XCTAssertEqual(LoomRegex.extract("a", pattern: "a($)", group: 1, cache: cache), "")

        let longA = String(repeating: "a", count: 4096)
        XCTAssertEqual(LoomRegex.matches(longA, pattern: "a+a+b", cache: cache), false)
        XCTAssertEqual(LoomRegex.matches(longA, pattern: "a*a+b", cache: cache), false)
        XCTAssertEqual(LoomRegex.matches(longA, pattern: "^a+a+b", cache: cache), false)
        XCTAssertEqual(LoomRegex.matches(longA, pattern: "[a-z]+[0-9]", cache: cache), false)
        XCTAssertEqual(LoomRegex.matches(longA, pattern: "a[a-z]+[0-9]", cache: cache), false)
        XCTAssertEqual(LoomRegex.matches(String(repeating: "ab", count: 2048), pattern: "ab[a-z]+[0-9]", cache: cache), false)
    }

    func testRepeatedUnicodeCapturesAfterAFailedRunAndBeforeOverlap() {
        let text = "яя!яяя7"
        XCTAssertEqual(LoomRegex.extract(text, pattern: "(я+)[0-9]", group: 1), "яяя")
        XCTAssertEqual(LoomRegex.extract(text, pattern: "(я{1,2})[0-9]", group: 1), "яя")
        XCTAssertEqual(LoomRegex.extract(text, pattern: "(я?)[0-9]", group: 1), "я")
        XCTAssertEqual(LoomRegex.extract("яяя", pattern: "^(я+)я$", group: 1), "яя")
        XCTAssertEqual(LoomRegex.extract("яяя", pattern: "^(я+)b?я$", group: 1), "яя")
    }
}
