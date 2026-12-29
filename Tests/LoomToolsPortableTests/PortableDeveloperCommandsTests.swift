import Foundation
import LoomCompiler
import LoomCore
@testable import LoomTools
import LoomUI
import XCTest

final class PortableDeveloperCommandsTests: XCTestCase {
    func testGraphPagesAreTheSameWithAnyNumberOfWorkers() throws {
        let screens = (100..<240).map { "screen\($0)" }
        let sources = Dictionary(uniqueKeysWithValues: screens.enumerated().map { index, id in
            (id, index % 7 == 0 ? "VStack { Text( }" : index % 3 == 0 ? "component Tag(label) { Text(label) }\nTag(label: \"a\")" : "Text(\"b\")")
        })
        func pages(workers: Int, limit: Int) throws -> [String] {
            var offset = 0, texts: [String] = []
            while true {
                let page = try LoomProjectGraph.slice("Tag", screens: screens.shuffled(), contracts: [], offset: offset, limit: limit, batch: 90, workers: workers) { id in
                    try LoomCompiler.compile(sources[id] ?? "")
                }
                texts.append(String(decoding: try JSONSerialization.data(withJSONObject: page, options: [.sortedKeys]), as: UTF8.self))
                guard let next = page["next"] as? Int else { return texts }
                offset = next
            }
        }
        for limit in [1, 5, 200] {
            let expected = try pages(workers: 1, limit: limit)
            XCTAssertGreaterThan(expected.count, 1)
            for workers in [2, 6] { XCTAssertEqual(try pages(workers: workers, limit: limit), expected) }
        }
        XCTAssertThrowsError(try LoomProjectGraph.slice("Tag", screens: screens, contracts: [], offset: -1, limit: 1, batch: 1, workers: 6) { _ in throw LoomToolError("unused") })
        let past = try LoomProjectGraph.slice("Tag", screens: screens, contracts: [], offset: 500, limit: 1, batch: 1, workers: 6) { _ in throw LoomToolError("unused") }
        XCTAssertEqual(past["scanned"] as? Int, 0)
    }

    func testStringSearchKeepsRankLengthAndKeyOrder() {
        let table = ["CHAT": "root", "chat.b": "second", "chat.a": "first",
                     "zchat": "inside", "a": "Chat", "b": "CHAT", "x": "none"]
        let keys = ["CHAT", "chat.a", "chat.b", "zchat", "a", "b"]
        let values = ["root", "first", "second", "inside", "Chat", "CHAT"]
        for limit in [Int.min, -1, 0, 1, 2, 3, 4, 5, 6, 7, Int.max] {
            let hits = LoomPortableFind.matchingStrings("cHaT", in: table, limit: limit)
            XCTAssertEqual(hits.map(\.key), Array(keys.prefix(max(0, limit))))
            XCTAssertEqual(hits.map(\.value), Array(values.prefix(max(0, limit))))
        }
        XCTAssertTrue(LoomPortableFind.matchingStrings(" ... ", in: table).isEmpty)
    }

    func testStringSearchKeepsUnicodeAndSplitWordMatches() {
        let table = ["É.chat": "first", "x.chat.e\u{301}": "second", "a": "é chat", "é": "Chat", "chat": "missing"]
        let hits = LoomPortableFind.matchingStrings("e\u{301}.CHAT", in: table, limit: 4)
        XCTAssertEqual(hits.map(\.key), ["É.chat", "x.chat.e\u{301}", "a", "é"])
        XCTAssertEqual(hits.map(\.value), ["first", "second", "é chat", "Chat"])
        XCTAssertEqual(LoomPortableFind.matchingStrings("É.Chat", in: table, limit: 2).map(\.key), ["É.chat", "x.chat.e\u{301}"])
    }

    func testALongDiffOfWindowsSourcesIsCutAtTheLineLimit() {
        let old = (1 ... 200).map { "Text(\"\($0)\")\r\n" }.joined()
        let new = old.replacingOccurrences(of: "Text", with: "Label")
        let diff = LoomPortableAST.shortDiff(from: old, to: new, name: "screen")
        XCTAssertTrue(diff.hasSuffix("more diff lines"), String(diff.suffix(80)))
        XCTAssertEqual(LoomTextMerge.lines(diff).count, LoomPortableAST.maxDiffLines + 1)
    }
}
