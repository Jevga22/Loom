import Foundation
import XCTest
@testable import LoomCore

final class RegexBoundaryTests: XCTestCase {
    func testASCIIAgainstFoundation() throws {
        let patterns = [#"\b\w+\b"#, #"\B\w"#, #"\b[a_]{1,3}\B"#, #"\B!\B"#, #"a\b|\B_"#, #"^\b.*\b$"#]
        let alphabet = ["a", "_", "!", "2"]
        for pattern in patterns {
            let reference = try NSRegularExpression(pattern: pattern)
            for code in 1...1365 {
                var value = code
                var input = ""
                while value > 1 {
                    input += alphabet[(value - 2) % 4]
                    value = (value - 2) / 4 + 1
                }
                let expected = reference.matches(in: input, range: NSRange(input.startIndex..., in: input)).map {
                    (input as NSString).substring(with: $0.range)
                }
                let actual = try XCTUnwrap(LoomRegex.findAll(input, pattern: pattern))
                XCTAssertEqual(actual, expected, "\(pattern) on \(input)")
                XCTAssertEqual(LoomRegex.matches(input, pattern: pattern), !expected.isEmpty)
            }
        }
    }
}
