import XCTest
@testable import LoomCore

final class LoomRegexTests: XCTestCase {
    func testBridgeReusesProgramsAndDecodesCaptureOffsets() {
        let cache = LoomRegex.ProgramCache()
        let pattern = #"([a-zé]+)=(\d+)"#
        XCTAssertEqual(LoomRegex.matches("café=42", pattern: pattern, cache: cache), true)
        XCTAssertNil(LoomRegex.matches("a", pattern: "[", cache: cache))
        XCTAssertEqual(LoomRegex.extract("café=42😀", pattern: pattern, group: 1, cache: cache), "café")
        XCTAssertEqual(LoomRegex.extract("café=42😀", pattern: pattern, group: 2, cache: cache), "42")
        XCTAssertNil(LoomRegex.extract("café=42", pattern: pattern, group: 9, cache: cache))
        XCTAssertEqual(LoomRegex.findAll("a1 b22 c333", pattern: #"[a-z](\d+)"#, limit: 2, group: 1, cache: cache), ["1", "22"])
        XCTAssertEqual(LoomRegex.findAll("@ab @abc @abcdefgh @abcdefghi x@valid123 @ok_1", pattern: "@[A-Za-z0-9_]{3,8}", firstMatchOnly: true, cache: cache), ["@abc"])
        XCTAssertEqual(LoomRegex.evaluationCost(inputBytes: 10, pattern: "(a{8}){4}"), 11 * 41)
        XCTAssertEqual(LoomRegex.problem(in: "(?:a)"), "groups without a capture (?:…) are not supported, write (…) (character 1)")
    }
}
