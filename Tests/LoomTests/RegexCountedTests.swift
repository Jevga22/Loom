import Foundation
import XCTest
@testable import LoomCore

final class RegexCountedTests: XCTestCase {
    func testSmallLanguagesAgainstFoundationAndExpandedForms() throws {
        let cases = [("a{0,3}b", "a?a?a?b"), ("(a|b){2,4}a", "(a|b)(a|b)(a|b)?(a|b)?a"),
                     ("(ab){1,}", "(ab)+"), ("a{2,}b{0,2}", "aa+b?b?"),
                     ("(a?b){2}", "(a?b)(a?b)"), ("(aa|a){1,3}b", "(aa|a)(aa|a)?(aa|a)?b")]
        for (pattern, expanded) in cases {
            let reference = try NSRegularExpression(pattern: pattern)
            for bits in 1..<128 {
                let input = String(String(bits, radix: 2).dropFirst().map { $0 == "1" ? Character("a") : Character("b") })
                let match = reference.firstMatch(in: input, range: NSRange(input.startIndex..., in: input))
                let expected = match.map { (input as NSString).substring(with: $0.range) }
                XCTAssertEqual(LoomRegex.extract(input, pattern: pattern), expected, "\(pattern) on \(input)")
                XCTAssertEqual(LoomRegex.matches(input, pattern: pattern), expected != nil)
                XCTAssertEqual(LoomRegex.findAll(input, pattern: pattern), LoomRegex.findAll(input, pattern: expanded))
            }
        }
    }
}
