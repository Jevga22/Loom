import XCTest
@testable import LoomCore

final class SegmentOptionsTests: XCTestCase {
    private func record(_ fields: [String: Value]) -> Value { .record(LoomRecord(fields)) }

    func testSegmentsReadTitlesAndRecords() {
        let options = LoomSegmentOption.read(.list([
            .string("All"),
            .int(7),
            record(["id": .string("gifts"), "title": .string("Gifts"), "icon": .string("icon:gift")]),
            record(["id": .string("posts"), "title": .string("Posts"), "icon": .string("")]),
        ]))
        XCTAssertEqual(options.map(\.id), ["0", "1", "gifts", "posts"])
        XCTAssertEqual(options.map(\.title), ["All", "7", "Gifts", "Posts"])
        XCTAssertEqual(options.map(\.icons), [[], [], ["icon:gift"], []])
        XCTAssertEqual(LoomSegmentOption.read(.null), [])
        XCTAssertEqual(LoomSegmentOption.read(.string("All")), [])
    }

    func testAnIconListReplacesTheSingleIconAndSkipsEmptyNames() {
        let options = LoomSegmentOption.read(.list([
            record(["id": .string("a"), "title": .string("A"), "icon": .string("single"),
                    "icons": .list([.string("first"), .string(""), .int(3), .string("second")])]),
            record(["id": .string("b"), "title": .string("B"), "icon": .string("single"), "icons": .list([])]),
        ]))
        XCTAssertEqual(options.map(\.icons), [["first", "second"], []])
    }

    func testARecordWithoutAnIdentifierIsReadAsText() {
        let untitled = record(["title": .string("All"), "icon": .string("icon:all")])
        let numbered = record(["id": .int(4), "title": .string("Missed")])
        let options = LoomSegmentOption.read(.list([untitled, numbered]))
        XCTAssertEqual(options.map(\.id), ["0", "1"])
        XCTAssertEqual(options.map(\.title), [untitled.text, numbered.text])
        XCTAssertEqual(options.map(\.icons), [[], []])
    }
}
