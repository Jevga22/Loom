import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class RegexCategoryTests: XCTestCase {
    func testEveryScalarOfTheBasicPlaneFallsInItsGeneralCategory() {
        var counts = [0, 0, 0]
        for code in 0 ... 0x1FFFF as ClosedRange<UInt32> {
            guard let scalar = Unicode.Scalar(code) else { continue }
            let expected: Int?
            switch scalar.properties.generalCategory {
            case .uppercaseLetter, .lowercaseLetter, .titlecaseLetter, .modifierLetter, .otherLetter: expected = 0
            case .nonspacingMark, .spacingMark, .enclosingMark: expected = 1
            case .decimalNumber, .letterNumber, .otherNumber: expected = 2
            default: expected = nil
            }
            for (i, category) in [LoomRegex.Categories.letter, .mark, .number].enumerated() {
                let found = category.contains(code)
                if found != (expected == i) { return XCTFail("U+\(String(code, radix: 16)) in class \(i): \(found)") }
                if found { counts[i] += 1 }
            }
        }
        XCTAssertTrue(counts.allSatisfy { $0 > 500 }, "\(counts)")
    }

    func testTrimmingEqualsTrimmingCharactersInTheInvertedAlphanumerics() throws {
        let runtime = try loomRuntime(#"""
        state out = nil
        on run(arg) { out = map(arg, s => regexExtract(s, "[\\p{L}\\p{M}\\p{N}]((.|\\n|\\r)*[\\p{L}\\p{M}\\p{N}])?") ?? "") }
        Text("")
        """#, trust: .app)
        let cores = ["hello", "two words", "Привет, мир", "Ёжик №5", "مرحبا بك", "مُحَمَّد", "e\u{301}", "a\u{323}\u{301}b", "٣ كتب", "x", "王小明", "𐐀", "line\nbreak"]
        let edges = ["", " ", "--", "!?", "\n\t", "🙂", "«", "»…", "_", "\u{200D}", "\u{301}"]
        let inputs = cores.flatMap { core in edges.flatMap { a in edges.map { a + core + $0 } } } + edges
        #if os(Linux) || os(Windows)
        let expected = inputs.map { input -> Value in
            let scalars = input.unicodeScalars
            let keep = CharacterSet.alphanumerics.contains
            guard let start = scalars.firstIndex(where: keep), let end = scalars.lastIndex(where: keep) else { return .string("") }
            return .string(String(scalars[start...end]))
        }
        #else
        let expected = inputs.map { Value.string($0.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)) }
        #endif
        _ = runtime.handle("run", [.list(inputs.map { .string($0) })])
        let actual = runtime.value(of: "out")?.asList ?? []
        XCTAssertEqual(actual.count, expected.count)
        for (i, value) in actual.enumerated() where value != expected[i] { XCTFail("\(inputs[i].debugDescription): \(value) is not \(expected[i])") }
    }
}
