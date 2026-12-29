import XCTest
@testable import LoomCore

final class LinkScannerTests: XCTestCase {
    private func scanned(_ text: String) -> [String] {
        LoomLinkScanner.ranges(in: Array(text.utf16)).map { (text as NSString).substring(with: $0) }
    }

    private func detected(_ text: String, mentions: Bool = false, hashtags: Bool = false, commands: Bool = false) -> [String] {
        detectedTextLinks(in: text, mentions: mentions, hashtags: hashtags, commands: commands).map(\.text)
    }

    func testDecomposedDomainLabelsKeepTheirOriginalUTF16Ranges() {
        let hosts = ["bücher.de", "bu\u{308}cher.de", "cafe\u{301}.com", "か\u{3099}.jp"]
        for host in hosts {
            let text = "🌍 (\(host)/docs)."
            let expected = NSRange(location: "🌍 (".utf16.count, length: (host + "/docs").utf16.count)
            XCTAssertEqual(LoomLinkScanner.ranges(in: Array(text.utf16)), [expected], text)
            #if !canImport(ObjectiveC)
            XCTAssertEqual(detectedTextLinks(in: text).map(\.range), [expected], text)
            #endif
        }
        XCTAssertEqual(scanned("\u{308}example.com"), ["example.com"])
        XCTAssertEqual(scanned("example.\u{308}com"), [])
        XCTAssertEqual(scanned("cafe\u{FE0F}.com"), [])
        XCTAssertEqual(scanned("slack://bu\u{308}cher.de"), [])
        XCTAssertEqual(scanned("first.last+tag@bu\u{308}cher.de"), ["first.last+tag@bu\u{308}cher.de"])
    }

    private var sentenceMarks: [String] {
        ["\u{061F}", "\u{060C}", "\u{061B}", "\u{06D4}", "\u{0964}", "\u{0965}",
         "\u{1362}", "\u{1363}", "\u{17D4}", "\u{05C3}", "\u{104B}", "\u{0F0D}"]
    }

    func testSentenceMarksAtTheEndOfLinksStayOutside() {
        let links = ["https://example.com/page", "https://example.com", "example.com/page"]
        let prefix = "👍🏽 ("
        for mark in sentenceMarks {
            for link in links {
                let plain = link + mark
                XCTAssertEqual(scanned(plain), [link], plain)
                let suffix = mark + mark + "!)."
                let text = prefix + link + suffix
                let range = NSRange(location: prefix.utf16.count, length: link.utf16.count)
                XCTAssertEqual(LoomLinkScanner.ranges(in: Array(text.utf16)), [range], text)
                #if !canImport(ObjectiveC)
                XCTAssertEqual(detectedTextLinks(in: text).map(\.range), [range], text)
                let runs = textLinkRuns(in: text)
                XCTAssertEqual(runs.map(\.linked), [false, true, false], text)
                XCTAssertEqual(runs.map(\.text), [prefix, link, suffix], text)
                #endif
            }
            XCTAssertEqual(scanned("example.com" + mark), ["example.com"], mark)
            XCTAssertEqual(scanned("person@example.com" + mark), ["person@example.com"], mark)
        }
    }

    func testSentenceMarksAloneDoNotBecomeSchemeOnlyLinks() {
        let schemes = ["http://", "https://", "FTP://", "tg://"]
        for scheme in schemes {
            for mark in sentenceMarks {
                for suffix in [mark, mark + mark + "!."] {
                    let text = scheme + suffix
                    XCTAssertEqual(scanned(text), [], text)
                    #if !canImport(ObjectiveC)
                    XCTAssertEqual(detected(text), [], text)
                    XCTAssertEqual(textLinkRuns(in: text).map(\.linked), [false], text)
                    #endif
                }
            }
        }
        XCTAssertEqual(scanned("https://["), [])
        XCTAssertEqual(scanned("https://[::1]/path"), ["https://[::1]/path"])
        XCTAssertEqual(scanned("https://例え.jp"), ["https://例え.jp"])
        XCTAssertEqual(scanned("https://localhost"), ["https://localhost"])
        XCTAssertEqual(scanned("https://؟ https://example.com"), ["https://example.com"])
        #if !canImport(ObjectiveC)
        XCTAssertEqual(detected("https://؟ https://example.com"), ["https://example.com"])
        #endif
    }

    func testSentenceMarksInsideLinkPathsAndQueriesStayInTheLink() {
        for mark in sentenceMarks {
            let links = [
                "https://example.com/a\(mark)b",
                "example.com/a\(mark)b",
                "https://example.com/page?q=a\(mark)b#c",
                "mailto:person@example.com?subject=a\(mark)b",
            ]
            assertLinksKeepTheirRanges(links)
        }
    }

    func testSentenceMarksDoNotChangeTONConnectCoverage() {
        for mark in sentenceMarks {
            let link = "tc://?domain=Alice.ton" + mark
            let units = Array(link.utf16)
            XCTAssertTrue(LoomLinkScanner.hasCompleteLinkTail(units, in: 0..<units.count), link)
            #if !canImport(ObjectiveC)
            XCTAssertEqual(detected(link), [link], link)
            #endif
        }
    }

    func testMixedCaseTONLinksKeepTheirSpellingAndRanges() {
        let links = ["MyWallet.ToN", "TG://?id=AbC", "tC://?domain=Alice"]
        let text = "🌍 " + links.joined(separator: ", ") + "."
        let found = detectedTextLinks(in: text).sorted { $0.range.location < $1.range.location }
        XCTAssertEqual(found.map(\.text), links)
        XCTAssertEqual(found.map(\.range), links.map { (text as NSString).range(of: $0) })
    }

    func testTONConnectLinksTakePriorityOverDomainsInsideTheirQueries() {
        let links = ["before.ton", "tc://?domain=Alice.ton&endpoint=localhost:8080", "tG://?domain=Bob.ToN&v=2", "after.ton"]
        let text = "🌍 " + links.joined(separator: " ")
        let found = detectedTextLinks(in: text).sorted { $0.range.location < $1.range.location }
        XCTAssertEqual(found.map(\.text), links)
        XCTAssertEqual(found.map(\.range), links.map { (text as NSString).range(of: $0) })
    }

    func testTONConnectLinksKeepTheirExistingQueryAndStandaloneDomainOrder() {
        let cases: [(String, [String])] = [
            ("tc://?id=a)b", ["tc://?id=a)b"]),
            ("tc://?id=abc after.ton", ["after.ton", "tc://?id=abc"]),
        ]
        for (text, links) in cases {
            let found = detectedTextLinks(in: text)
            XCTAssertEqual(found.map(\.text), links, text)
            XCTAssertEqual(found.map(\.range), links.map { (text as NSString).range(of: $0) }, text)
        }
    }

    func testTONConnectLinksKeepSeparateDomainsAcrossLinkBreaks() {
        for separator in ["，", "。", "<", "\"", "«", ")(", "]["] {
            let text = "🌍 tc://?domain=Alice.ton\(separator)other.ton"
            let source = text as NSString
            let separatorRange = source.range(of: separator)
            let domain = source.range(of: "other.ton")
            let found = detectedTextLinks(in: text)
            XCTAssertTrue(found.contains { $0.range == domain && $0.text == "other.ton" }, text)
            XCTAssertFalse(found.contains { $0.range.location < separatorRange.location && $0.range.upperBound > separatorRange.upperBound }, text)
        }
    }

    func testTheWorkForTONDomainsGrowsInStepWithTheText() throws {
        let regex = try XCTUnwrap(LoomLinkDetector.tonRegex)
        func steps(_ unit: String, _ length: Int) -> Int {
            let text = String(String(repeating: unit, count: length).prefix(length))
            var steps = 0
            regex.enumerateMatches(in: text, options: .reportProgress, range: NSRange(location: 0, length: length)) { _, flags, _ in
                if flags.contains(.progress) { steps += 1 }
            }
            return steps
        }
        for unit in ["a.", "1.", "a-", "www.", "x.tonx"] {
            let single = steps(unit, 8192), double = steps(unit, 16384)
            XCTAssertGreaterThan(single, 0, unit)
            XCTAssertLessThan(Double(double), Double(single) * 2.05, unit)
        }
    }

    func testTONDomainsAreFoundWhereTheUnboundedPatternFindsThem() throws {
        let regex = try XCTUnwrap(LoomLinkDetector.tonRegex)
        let unbounded = try NSRegularExpression(pattern: #"\b[a-zA-Z0-9.-]+\.(?i:ton)\b"#)
        let parts = ["", "a", "b1", "-", ".", ".ton", ".ToN", "tonx", "_", " ", "é", "я", "日", "٣", "\u{301}", "\u{AD}", "\u{200D}", "👍", "/"]
        var found = 0
        for first in parts { for second in parts { for third in parts { for last in ["", ".ton", ".ton-", ".tonx"] {
            let text = first + second + third + last
            let range = NSRange(location: 0, length: text.utf16.count)
            let expected = unbounded.matches(in: text, range: range).map(\.range)
            XCTAssertEqual(regex.matches(in: text, range: range).map { $0.range(at: 1) }, expected, text.debugDescription)
            found += expected.count
        } } } }
        XCTAssertGreaterThan(found, 4_000)
        XCTAssertEqual(detected("send it to --wallet.ton"), ["wallet.ton"])
    }

    func testDecomposedMailNamesKeepTheirOriginalUTF16Ranges() {
        let addresses = [
            "josé@example.com", "jose\u{301}@example.com", "e\u{301}ric@example.com", "सीता@example.com",
            "a\u{323}\u{302}.sales@example.com", "jet.li+e\u{301}@example.com",
            "cafe\u{301}.com+news@example.com", "mailto:jose\u{301}%23tag@example.com?subject=hi",
        ]
        for address in addresses {
            let prefix = "👋 ("
            let text = prefix + address + ") @friend #news"
            let expected = NSRange(location: prefix.utf16.count, length: address.utf16.count)
            XCTAssertEqual(LoomLinkScanner.ranges(in: Array(text.utf16)), [expected], text)
            #if !canImport(ObjectiveC)
            let links = detectedTextLinks(in: text, mentions: true, hashtags: true)
            XCTAssertEqual(links.map(\.text), [address, "@friend", "#news"], text)
            XCTAssertEqual(links.first?.range, expected, text)
            XCTAssertEqual(links.first.map { Array($0.text.utf16) }, Array(address.utf16), text)
            #endif
        }
    }

    func testHashInMailLocalPartKeepsAdjacentHashtagSeparate() {
        let address = "john#tag@example.com"
        let text = "\(address) #swift"
        XCTAssertEqual(scanned(text), [address])
        #if !canImport(ObjectiveC)
        XCTAssertEqual(detected(text, hashtags: true), [address, "#swift"])
        #endif
    }

    func testUnicodeDecimalDigitsStayInDomainsAndMailAddresses() {
        assertLinksKeepTheirRanges([
            "قسم١بريد.com", "مثال١٢.com", "नमस्ते२घर.com/docs", "例２.jp", "abc𝟙def.com", "bar٢\u{301}.com",
            "user@مثال١٢.com", "mailto:user@مثال١٢.com?subject=x", "foo२bar@example.com",
            "jet.li+२tag@example.org", "mailto:foo२bar@example.com",
        ])
    }

    func testMailtoKeepsRecipientsAndHeadersInOneLink() {
        assertLinksKeepTheirRanges([
            "mailto:alice@example.com,bob@example.org",
            "mailto:alice@example.com,bob@example.org?subject=One,Two",
            "MAILTO:a@x.com,b+news@y.org,jose\u{301}%23tag@z.net?cc=c@x.com,d@y.org&subject=Hi%20all",
            "mailto:a@x.com,b@y.org?body=See(https%3A%2F%2Fexample.com)",
        ])
    }

    private func assertLinksKeepTheirRanges(_ links: [String]) {
        for link in links {
            let prefix = "👋 ("
            let text = prefix + link + ")."
            let range = NSRange(location: prefix.utf16.count, length: link.utf16.count)
            XCTAssertEqual(LoomLinkScanner.ranges(in: Array(text.utf16)), [range], text)
            #if !canImport(ObjectiveC)
            XCTAssertEqual(detectedTextLinks(in: text, mentions: true).map(\.range), [range], text)
            let runs = textLinkRuns(in: text)
            XCTAssertEqual(runs.map(\.linked), [false, true, false], text)
            XCTAssertEqual(runs.map { Array($0.text.utf16) }, [prefix, link, ")."].map { Array($0.utf16) }, text)
            #endif
        }
    }

    func testLinksTakePriorityOverMentionsAndHashtags() {
        XCTAssertEqual(detected("Check https://t.me/alice/#tag and @bob #swift /start and https://example.com/@carol", mentions: true, hashtags: true, commands: true).sorted(),
                       ["#swift", "/start", "@bob", "https://example.com/@carol", "https://t.me/alice/#tag"])
        XCTAssertEqual(detected("john@example.com", mentions: true), ["john@example.com"])
    }

    func testHashtagsAndCommandsKeepSupplementaryLettersInUTF16Ranges() {
        let text = "😊 #𠮷野家 #東京𠮷! /𠮷 #cafe\u{301}😄 @alice𠮷"
        let links = detectedTextLinks(in: text, mentions: true, hashtags: true, commands: true)
        let expected = ["#𠮷野家", "#東京𠮷", "/𠮷", "#cafe\u{301}", "@alice"]
        XCTAssertEqual(links.map(\.text), expected)
        XCTAssertEqual(links.map(\.range), expected.map { (text as NSString).range(of: $0) })
    }

    func testKeycapEmojiAreNotHashtags() {
        XCTAssertEqual(detected("Press #️⃣ now", hashtags: true), [])
        XCTAssertEqual(detected("Press *️⃣ or 5️⃣", hashtags: true), [])
        XCTAssertEqual(detected("Use #tag\u{fe0f}\u{20e3} now", hashtags: true), ["#tag\u{fe0f}\u{20e3}"])
        XCTAssertEqual(detected("Use #cafe\u{301} now", hashtags: true), ["#cafe\u{301}"])
        XCTAssertEqual(detected("Use #葛\u{e0100}城 now", hashtags: true), ["#葛\u{e0100}城"])
    }

    func testLinkRunsSplitTextAroundLinks() {
        let runs = textLinkRuns(in: "Site: https://example.com/a, mail john@example.com!")
        XCTAssertEqual(runs.map(\.text), ["Site: ", "https://example.com/a", ", mail ", "john@example.com", "!"])
        XCTAssertEqual(runs.map(\.linked), [false, true, false, true, false])
    }

    func testEarlierColonsDoNotHideLinksWithoutADot() {
        XCTAssertEqual(detected("Wallet: tc://?domain=Alice"), ["tc://?domain=Alice"])
        #if !canImport(ObjectiveC)
        let cases: [(String, [String])] = [
            ("Wiki: http://localhost/x", ["http://localhost/x"]),
            (":) tg://settings", ["tg://settings"]),
            ("From: Anna, re: the wiki: http://localhost/x", ["http://localhost/x"]),
            ("cc:a/b tg://settings", ["tg://settings"]),
            ("Wiki: a/b, note: c//d", []),
        ]
        for (text, expected) in cases { XCTAssertEqual(detected(text), expected, text) }
        let runs = textLinkRuns(in: "Open: tg://resolve?domain=durov")
        XCTAssertEqual(runs.map(\.text), ["Open: ", "tg://resolve?domain=durov"])
        XCTAssertEqual(runs.map(\.linked), [false, true])
        #endif
    }

    func testATextOfLinksOnlyGivesEachOfThem() {
        for count in [1, 4, 5, 1_000] {
            let units = Array(String(repeating: "a.de ", count: count).utf16)
            XCTAssertEqual(LoomLinkScanner.ranges(in: units), (0 ..< count).map { NSRange(location: $0 * 5, length: 4) })
        }
        XCTAssertEqual(LoomLinkScanner.ranges(in: []), [])
        XCTAssertTrue(LoomLinkScanner.hasCompleteLinkTail([], in: 0 ..< 0))
    }

    func testTheTONExpressionsRunOnlyForTextsThatTheyCanMatch() throws {
        for text in ["see https://telegram.org/a?b=c", "one. Two, e.g. this", "@durov #tag", "100 tons", "a.to", "a. ton", "tg://resolve", "tg:/?a", "://", ".to", ""] {
            XCTAssertFalse(LoomLinkDetector.mayHoldTonDomain(Array(text.utf16)), text)
            XCTAssertFalse(LoomLinkDetector.mayHoldTonConnectLink(Array(text.utf16)), text)
        }
        let domain = try XCTUnwrap(LoomLinkDetector.tonRegex)
        let connect = try XCTUnwrap(LoomLinkDetector.tonConnectRegex)
        var domains = 0, connects = 0
        for value in UInt32(0) ... 0x1FFFF {
            guard let scalar = Unicode.Scalar(value), value < 0x80 || scalar.properties.isCased || scalar.properties.changesWhenCaseMapped else { continue }
            let letter = String(scalar)
            for text in ["a.\(letter)on", "a.t\(letter)n", "a.to\(letter)", "a\(letter)ton", "t\(letter)://?a", "tg\(letter)//?a", "tg://\(letter)a"] {
                let units = Array(text.utf16)
                let range = NSRange(location: 0, length: units.count)
                if domain.firstMatch(in: text, range: range) != nil {
                    XCTAssertTrue(LoomLinkDetector.mayHoldTonDomain(units), text)
                    domains += 1
                }
                if connect.firstMatch(in: text, range: range) != nil {
                    XCTAssertTrue(LoomLinkDetector.mayHoldTonConnectLink(units), text)
                    connects += 1
                }
            }
        }
        XCTAssertGreaterThanOrEqual(domains, 7)
        XCTAssertGreaterThanOrEqual(connects, 6)
    }

    func testLongHostileTextScansInLinearTime() {
        for piece in ["a.", "(", "https://a(", "a@", "://", "https://a)", "a.com/", "@a.com", "mailto:", "a&", "a.com+", "a.com+@", "www.", "-"] {
            func seconds(_ count: Int) -> Double {
                let units = Array(String(repeating: piece, count: count).utf16)
                let started = ProcessInfo.processInfo.systemUptime
                _ = LoomLinkScanner.ranges(in: units)
                return ProcessInfo.processInfo.systemUptime - started
            }
            _ = seconds(2_000)
            XCTAssertLessThan(seconds(64_000), max(seconds(8_000) * 40, 0.5), piece)
        }
    }

    func testQuickLettersAndDigitsAreThoseOfTheCharacterSet() {
        for value in UInt32(0) ... 0x2FFFF {
            guard let scalar = UnicodeScalar(value) else { continue }
            let units = Array(String(Character(scalar)).utf16)
            XCTAssertEqual(LoomLinkDetector.isAlphanumeric(units, at: 0), CharacterSet.alphanumerics.contains(scalar), String(value, radix: 16))
        }
    }

    func testZonesOfEveryLengthAndScriptEndADomain() {
        for zone in LoomLinkScanner.zones {
            XCTAssertEqual(detectedTextLinks(in: "see site.\(zone) now").map(\.text), ["site.\(zone)"], zone)
            XCTAssertEqual(detectedTextLinks(in: "see site.\(zone)qq now").map(\.text), [], zone)
        }
        for zone in ["COM", "Net", "oRG"] { XCTAssertEqual(detectedTextLinks(in: "see site.\(zone) now").map(\.text), ["site.\(zone)"]) }
        for text in ["see site.RU now", "see site.Google now", "see site.internationalcom now"] { XCTAssertEqual(detectedTextLinks(in: text).map(\.text), [], text) }
    }

    func testTheTextOfEachLinkIsThatOfItsRange() {
        let piece = "👨‍👩‍👧 é #тег😀 @name, 𝒳 https://example.com/путь/😀?q=1 e\u{301} site.рф /go 中文 a.b@mail.org "
        let text = String(repeating: piece, count: 40)
        let links = detectedTextLinks(in: text, mentions: true, hashtags: true, commands: true)
        XCTAssertGreaterThan(links.count, 200)
        for link in links { XCTAssertEqual(link.text, (text as NSString).substring(with: link.range)) }
    }
}

extension LoomLinkScanner {
    static let zones = Set("""
    ae ai ar at au be bg bid biz bo br bs ca cc ch cl club cm cn co com cx cz de dk edu ee es eu fi fm fr gdn gl google gov gr \
    hk hn hr hu id ie il in info io ir is it jo jp kr la lc li link lk loan lt lu lv ly ma me ms mx my net nl no nz online org \
    ph pk pl pn pt pw ro rs ru sa se sg si site sk so social st tech th tm tn to tr tt tv tw ua uk us uy va vip vn wang win xin xyz za \
    рф рус укр भारत ભારત ਭਾਰਤ ไทย امارات السعودية مليسيا مصر
    """.split(separator: " ").map(String.init))
}
