@testable import LoomSpelling
import XCTest

final class SpellingDamageTests: XCTestCase {
    private func seconds(_ work: () throws -> Void) rethrows -> Double {
        let start = Date()
        try work()
        return Date().timeIntervalSince(start)
    }

    func testARuleTableOfRepeatedEndingsHasALimit() throws {
        let rules = (0 ..< 6_000).map { "SFX A 0 a/AB [a\($0)]" }.joined(separator: "\n"), more = (0 ..< 6_000).map { "SFX B 0 a/BA [a\($0)]" }.joined(separator: "\n")
        let pairs = (0 ..< 4_000).map { "REP a \($0)a" }.joined(separator: "\n")
        let dictionary = try SpellingSamples.dictionary("SET UTF-8\nTRY ab\nCHECKCOMPOUNDREP\nCOMPOUNDFLAG C\nCOMPOUNDMIN 1\nREP 4000\n\(pairs)\nSFX A Y 6000\n\(rules)\nSFX B Y 6000\n\(more)\n", "3\na/ABC\naa/ABC\naab/BC\n")
        let word = String(repeating: "a", count: 60) + "x"
        let took = seconds {
            XCTAssertTrue(dictionary.accepts(word))
            _ = dictionary.suggestions(for: word, limit: 8)
        }
        XCTAssertLessThan(took, 8)
    }

    func testALongWordOfRepeatedPartsHasALimit() throws {
        let dictionary = try SpellingSamples.dictionary("SET UTF-8\nCOMPOUNDMIN 1\nCOMPOUNDFLAG c\nCOMPOUNDRULE 2\nCOMPOUNDRULE a*b*a*b*a*b*x\nCOMPOUNDRULE b*a*b*a*x\n",
                                                        "6\na/cab\naa/cab\naaa/cab\naaaa/cab\naaaaa/cab\nx/x\n")
        let took = seconds {
            _ = dictionary.accepts(String(repeating: "a", count: 127) + "b")
            _ = dictionary.accepts(String(repeating: "-", count: 126) + "b")
            _ = dictionary.suggestions(for: String(repeating: "a", count: 60) + "b")
        }
        XCTAssertLessThan(took, 8)
    }

    func testLongRowsOfSpacesAreReadOnce() throws {
        let took = try seconds {
            let dictionary = try SpellingSamples.dictionary("SET UTF-8\n", "2\na" + String(repeating: " ", count: 300_000) + "b\ncat" + String(repeating: " ", count: 300_000) + "po:noun\n")
            XCTAssertTrue(dictionary.accepts("cat"))
        }
        XCTAssertLessThan(took, 5)
    }

    func testManyFlagsAndBreaksHaveALimit() throws {
        let flags = (1 ... 60_000).map(String.init).joined(separator: ","), endings = Array(repeating: "SFX 65001 0 a .", count: 1_000).joined(separator: "\n")
        let first = try SpellingSamples.dictionary("SET UTF-8\nFLAG num\nAF 1\nAF \(flags)\nCOMPOUNDMIN 1\nCOMPOUNDFLAG 1\nSFX 65001 Y 1000\n\(endings)\n", "2\na/1\naa/1\n")
        let breaks = (0 ..< 60).map { "BREAK " + ["a", "^a", "a$"][$0 % 3] }.joined(separator: "\n")
        let second = try SpellingSamples.dictionary("SET UTF-8\nBREAK 60\n\(breaks)\n", "1\nb\n"), word = String(repeating: "a", count: 127)
        let took = seconds {
            _ = first.accepts(word + "x")
            _ = second.accepts(word)
        }
        XCTAssertLessThan(took, 5)
    }

    func testRandomDamageEnds() throws {
        let affixes = Array("SET UTF-8\nTRY ab\nCOMPOUNDFLAG C\nCOMPOUNDMIN 1\nCHECKCOMPOUNDREP\nREP 2\nREP a b\nREP b ab\nPFX P Y 2\nPFX P 0 b/S .\nPFX P a 0/P [^b]\nSFX S Y 3\nSFX S 0 a/SC .\nSFX S a b/S a\nSFX S b 0/P [ab]\nCOMPOUNDRULE 1\nCOMPOUNDRULE S*C?P*\nBREAK 2\nBREAK a\nBREAK b$\n".utf8)
        let words = Array("4\na/SC\nab/PSC\nbab/S\nb/C\n".utf8)
        var random = SpellingIndexTests.Dice(state: 0x5EED)
        for _ in 0 ..< 120 {
            var damaged = affixes, list = words
            for _ in 0 ..< Int.random(in: 1 ... 6, using: &random) {
                let byte = UInt8.random(in: 0 ... 255, using: &random)
                if Bool.random(using: &random) { damaged[Int.random(in: 0 ..< damaged.count, using: &random)] = byte } else { list[Int.random(in: 0 ..< list.count, using: &random)] = byte }
            }
            guard let dictionary = LoomSpellingDictionary(affixes: damaged, words: list) else { continue }
            _ = dictionary.accepts("abababababababababa")
            _ = dictionary.suggestions(for: "abbabx", limit: 3)
        }
    }
}
