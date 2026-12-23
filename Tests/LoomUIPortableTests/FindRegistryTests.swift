import XCTest
@testable import LoomUI

final class FindRegistryTests: XCTestCase {
    private struct Entry: FindEntry {
        let sourceRange: NSRange
        let glyphs: LoomFindGlyphGroup
    }

    private final class Layer {}

    private func glyphs(_ locations: [Int]) -> LoomFindGlyphGroup {
        var group = LoomFindGlyphGroup()
        for location in locations {
            group.append(LoomFindGlyph(range: NSRange(location: location, length: 1), rect: CGRect(x: location * 10, y: 0, width: 10, height: 10), line: 0))
        }
        return group
    }

    private func filled() -> (registry: FindRegistry<Entry>, segments: [LoomRenderedTextSegment]) {
        var registry = FindRegistry<Entry>()
        let segments = registry.add(glyphs([0, 1, 2, 5, 6]), of: "abcdefg", entry: Entry.init)
        return (registry, segments)
    }

    func testVisiblePiecesOfATextBecomeSegments() {
        let (registry, segments) = filled()
        XCTAssertEqual(segments.map(\.text), ["abc", "fg"])
        XCTAssertEqual(segments.map(\.id.index), [0, 1])
        XCTAssertEqual(registry.entries.map(\.sourceRange), [NSRange(location: 0, length: 3), NSRange(location: 5, length: 2)])
        let match = LoomRenderedTextMatch(segmentID: segments[1].id, range: NSRange(location: 1, length: 1))
        XCTAssertEqual(registry.entry(for: match)?.rects(of: match), [CGRect(x: 60, y: 0, width: 10, height: 10)])
        XCTAssertEqual(registry.entry(for: match)?.rects(of: match, in: CGRect(x: 0, y: 0, width: 64, height: 5)), [CGRect(x: 60, y: 0, width: 4, height: 5)])
        XCTAssertEqual(registry.entry(for: match)?.rects(of: match, in: CGRect(x: 0, y: 0, width: 60, height: 5)), [])
    }

    func testMatchesEndWithTheirSnapshot() {
        var (registry, segments) = filled()
        func match(_ location: Int, _ length: Int, segment: Int = 0) -> LoomRenderedTextMatch {
            LoomRenderedTextMatch(segmentID: segments[segment].id, range: NSRange(location: location, length: length))
        }
        XCTAssertNotNil(registry.entry(for: match(0, 3)))
        for wrong in [match(0, 4), match(2, 2), match(1, 0), match(-1, 1), match(4, 1)] { XCTAssertNil(registry.entry(for: wrong)) }
        XCTAssertTrue(registry.accepts([match(0, 1), match(1, 1)], selected: match(1, 1)))
        XCTAssertTrue(registry.accepts([], selected: nil))
        XCTAssertFalse(registry.accepts([match(0, 1)], selected: match(1, 1)))
        XCTAssertFalse(registry.accepts([match(0, 1), match(0, 9)], selected: nil))
        registry.invalidate()
        XCTAssertTrue(registry.entries.isEmpty)
        segments += registry.add(glyphs([0, 1, 2]), of: "abc", entry: Entry.init)
        XCTAssertNil(registry.entry(for: match(0, 1)))
        XCTAssertNotNil(registry.entry(for: match(0, 1, segment: 2)))
    }

    func testOneNotificationWaitsAtATime() {
        var registry = FindRegistry<Entry>()
        XCTAssertFalse(registry.startNotifying(false))
        XCTAssertTrue(registry.startNotifying(true))
        registry.invalidate()
        XCTAssertFalse(registry.startNotifying(true))
        registry.notified()
        XCTAssertTrue(registry.startNotifying(true))
    }

    func testTextsThatCannotBeReadAreReported() {
        let clip = CGRect(x: 0, y: 0, width: 5, height: 5)
        func omission(_ facts: FindTextFacts, clip: CGRect? = clip) -> LoomRenderedTextSnapshot.Omission? { facts.omission { clip }.omitted }
        XCTAssertEqual(FindTextFacts().omission { clip }.clip, clip)
        XCTAssertNil(omission(FindTextFacts()))
        XCTAssertEqual(omission(FindTextFacts(), clip: nil), .unsupportedContent)
        XCTAssertEqual(omission(FindTextFacts(isPlain: false)), .unsupportedContent)
        XCTAssertEqual(omission(FindTextFacts(isDisplayed: false)), .unrealizedContent)
        XCTAssertEqual(omission(FindTextFacts(isLaidOut: false)), .unrealizedContent)
        XCTAssertNil(omission(FindTextFacts(isEmpty: true, isDisplayed: false)))
        XCTAssertNil(omission(FindTextFacts(isLaidOut: false, isSecret: true)))
        XCTAssertNil(FindTextFacts(isSecret: true).omission { clip }.clip)
    }

    func testHighlightsOfOneLayerShareAMark() {
        let (_, segments) = filled()
        let matches = [(0, 0), (0, 1), (1, 0), (0, 2)].map { LoomRenderedTextMatch(segmentID: segments[$0.0].id, range: NSRange(location: $0.1, length: 1)) }
        XCTAssertEqual(FindHighlights<Layer>.runs(matches).map(\.count), [2, 1, 1])
        XCTAssertTrue(FindHighlights<Layer>.runs([]).isEmpty)
        let a = Layer(), b = Layer(), rect = CGRect(x: 0, y: 0, width: 1, height: 1), other = CGRect(x: 2, y: 0, width: 1, height: 1)
        var highlights = FindHighlights<Layer>()
        highlights.add([rect], to: a, selected: false)
        highlights.add([rect], to: b, selected: true)
        highlights.add([other], to: a, selected: true)
        highlights.add([other], to: a, selected: false)
        XCTAssertEqual(highlights.marks.count, 2)
        XCTAssertTrue(highlights.marks[0].layer === a)
        XCTAssertEqual(highlights.marks[0].normal, [rect, other])
        XCTAssertEqual(highlights.marks[0].selected, [other])
        XCTAssertEqual(highlights.marks[1].normal, [])
    }
}
