import Foundation

protocol FindEntry {
    var sourceRange: NSRange { get }
    var glyphs: LoomFindGlyphGroup { get }
}

extension FindEntry {
    func rects(of match: LoomRenderedTextMatch) -> [CGRect] {
        glyphs.rects(in: NSRange(location: sourceRange.location + match.range.location, length: match.range.length))
    }

    func rects(of match: LoomRenderedTextMatch, in clip: CGRect) -> [CGRect] {
        rects(of: match).compactMap { $0.cut(to: clip) }
    }
}

struct FindRegistry<Entry: FindEntry> {
    private(set) var generation = UUID()
    private(set) var entries: [Entry] = []
    private(set) var isNotifying = false

    func entry(for match: LoomRenderedTextMatch) -> Entry? {
        let id = match.segmentID, range = match.range
        guard id.generation == generation, entries.indices.contains(id.index), range.location >= 0, range.length > 0 else { return nil }
        let entry = entries[id.index]
        guard range.location <= entry.sourceRange.length, range.length <= entry.sourceRange.length - range.location else { return nil }
        return entry
    }

    func accepts(_ matches: [LoomRenderedTextMatch], selected: LoomRenderedTextMatch?) -> Bool {
        matches.allSatisfy { entry(for: $0) != nil } && selected.map(matches.contains) != false
    }

    mutating func add(_ glyphs: LoomFindGlyphGroup, of text: NSString, entry: (NSRange, LoomFindGlyphGroup) -> Entry) -> [LoomRenderedTextSegment] {
        var segments: [LoomRenderedTextSegment] = []
        glyphs.forEachSegment { range, glyphs in
            let id = LoomRenderedTextID(generation: generation, index: entries.count)
            segments.append(LoomRenderedTextSegment(id: id, text: text.substring(with: range), sourceRange: range))
            entries.append(entry(range, glyphs))
        }
        return segments
    }

    mutating func invalidate() {
        generation = UUID()
        entries.removeAll()
    }

    mutating func startNotifying(_ isObserved: Bool) -> Bool {
        guard isObserved, !isNotifying else { return false }
        isNotifying = true
        return true
    }

    mutating func notified() { isNotifying = false }
}

struct FindTextFacts {
    var isLaidOut = true
    var isSecret = false
    var isEmpty = false
    var isDisplayed = true
    var isPlain = true

    func omission(clip: () -> CGRect?) -> (omitted: LoomRenderedTextSnapshot.Omission?, clip: CGRect?) {
        guard !isSecret else { return (nil, nil) }
        guard isLaidOut else { return (.unrealizedContent, nil) }
        guard isDisplayed else { return (isEmpty ? nil : .unrealizedContent, nil) }
        guard isPlain, let clip = clip() else { return (.unsupportedContent, nil) }
        return (nil, clip)
    }
}

struct FindHighlights<Layer: AnyObject> {
    private(set) var marks: [(layer: Layer, normal: [CGRect], selected: [CGRect])] = []
    private var places: [ObjectIdentifier: Int] = [:]

    static func runs(_ matches: [LoomRenderedTextMatch]) -> [ArraySlice<LoomRenderedTextMatch>] {
        var runs: [ArraySlice<LoomRenderedTextMatch>] = [], rest = matches[...]
        while let first = rest.first {
            let run = rest.prefix { $0.segmentID == first.segmentID }
            runs.append(run)
            rest = rest.dropFirst(run.count)
        }
        return runs
    }

    mutating func add(_ rects: [CGRect], to layer: Layer, selected: Bool) {
        let index = places[ObjectIdentifier(layer)] ?? marks.count
        if index == marks.count {
            places[ObjectIdentifier(layer)] = index
            marks.append((layer, [], []))
        }
        if selected { marks[index].selected += rects } else { marks[index].normal += rects }
    }
}
