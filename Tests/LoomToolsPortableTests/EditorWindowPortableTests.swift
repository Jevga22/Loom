import LoomCore
@testable import LoomTools
import XCTest

final class EditorWindowPortableTests: XCTestCase {
    func testLiteralPrefixTruncatesListsAndSortedRecords() {
        XCTAssertEqual(Value.list([.string("alpha"), .int(2)]).literalPrefix(12), "[\"alpha\", 2]")
        XCTAssertEqual(Value.list([.string("alpha"), .int(2)]).literalPrefix(5), "[\"alp")
        XCTAssertEqual(Value.record(["b": .int(2), "a": .string("x")]).literalPrefix(14), "[\"a\": \"x\", \"b\"")
        XCTAssertEqual(Value.int(42).literalPrefix(0), "")
    }
}
