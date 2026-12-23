import Foundation
import LoomGeometry

public struct LoomGlyphCluster: Equatable {
    public let range: NSRange
    public let advance: CGFloat
    public let rightToLeft: Bool

    public init(range: NSRange, advance: CGFloat, rightToLeft: Bool = false) {
        self.range = range
        self.advance = advance
        self.rightToLeft = rightToLeft
    }
}

public protocol LoomTextShaper: AnyObject {
    func clusters(of text: String, font: LoomFont, kern: CGFloat) -> [LoomGlyphCluster]
}

public struct LoomClusterStyle {
    public var font: LoomFont
    public var color: LoomColor?
    public var kern: CGFloat
    public var strikethrough: Bool
    public var underline: Bool

    public init(font: LoomFont, color: LoomColor? = nil, kern: CGFloat = 0, strikethrough: Bool = false, underline: Bool = false) {
        self.font = font
        self.color = color
        self.kern = kern
        self.strikethrough = strikethrough
        self.underline = underline
    }
}

public final class LoomClusterLine: LoomLineGeometry {
    enum Direction {
        case leftToRight
        case rightToLeft
        case number
        case numberSeparator
        case numberSign
        case neutral

        var isStrong: Bool { self == .leftToRight || self == .rightToLeft }
    }

    struct Cluster {
        let range: NSRange
        let advance: CGFloat
        let direction: Direction
        let isWhitespace: Bool
        let style: LoomClusterStyle
        var isToken = false
    }

    public struct Glyphs {
        public let range: NSRange
        public let x: CGFloat
        public let advance: CGFloat
        public let isRightToLeft: Bool
        public let isToken: Bool
        public let style: LoomClusterStyle

        var leadingEdge: CGFloat { isRightToLeft ? x + advance : x }
        var trailingEdge: CGFloat { isRightToLeft ? x : x + advance }
    }

    public let characterRange: NSRange
    public let metrics: LoomLineMetrics
    public let glyphs: [Glyphs]
    let clusters: [Cluster]
    private let logical: [Int]
    private let isRightToLeft: Bool

    init(_ clusters: [Cluster], range: NSRange, isRightToLeft: Bool) {
        self.clusters = clusters
        self.isRightToLeft = isRightToLeft
        characterRange = range
        let levels = Self.levels(clusters, isRightToLeft: isRightToLeft)
        let trailing = clusters.reversed().prefix { $0.isWhitespace }.reduce(0) { $0 + $1.advance }
        let start = isRightToLeft ? -trailing : 0
        var x = start
        var placed: [Glyphs] = []
        var order: [Int] = []
        placed.reserveCapacity(clusters.count)
        for index in Self.visualOrder(levels) {
            let cluster = clusters[index]
            placed.append(Glyphs(range: cluster.range, x: x, advance: cluster.advance, isRightToLeft: levels[index] % 2 == 1,
                                 isToken: cluster.isToken, style: cluster.style))
            order.append(index)
            x += cluster.advance
        }
        glyphs = placed
        logical = placed.indices.filter { !placed[$0].isToken }.sorted { order[$0] < order[$1] }
        let fonts = clusters.map(\.style.font)
        metrics = LoomLineMetrics(width: x - start, trailingWhitespace: trailing, ascent: fonts.map(\.ascender).max() ?? 0,
                                  descent: fonts.map { -$0.descender }.max() ?? 0, leading: fonts.map(\.leading).max() ?? 0)
    }

    public var startsRightToLeft: Bool { glyphs.first?.isRightToLeft ?? false }
    public var containsRightToLeft: Bool { glyphs.contains(where: \.isRightToLeft) }
    public var mixesDirections: Bool {
        guard let first = glyphs.first?.isRightToLeft else { return false }
        return glyphs.contains { $0.isRightToLeft != first }
    }

    public var runsLeftToRight: Bool { !containsRightToLeft }
    public var glyphCount: Int { glyphs.count }

    public var directionRuns: [LoomLineRun] {
        var result: [LoomLineRun] = []
        for glyph in glyphs {
            let extent = LoomLineExtent(minX: glyph.x, maxX: glyph.x + glyph.advance)
            if let last = result.last, last.isRightToLeft == glyph.isRightToLeft, last.isToken == glyph.isToken,
               NSMaxRange(last.range) == glyph.range.location || NSMaxRange(glyph.range) == last.range.location {
                result[result.count - 1] = LoomLineRun(range: NSUnionRange(last.range, glyph.range), extent: last.extent?.union(extent) ?? extent,
                                                       isRightToLeft: last.isRightToLeft, isToken: last.isToken)
            } else {
                result.append(LoomLineRun(range: glyph.range, extent: extent, isRightToLeft: glyph.isRightToLeft, isToken: glyph.isToken))
            }
        }
        return result
    }

    public var contextColorStart: Int? { glyphs.first { $0.style.color == nil }?.range.location }

    public func caret(at index: Int) -> LoomLineCaret {
        guard let first = logical.first, let last = logical.last else { return LoomLineCaret(primary: 0, secondary: 0) }
        if index <= characterRange.location {
            let edge = glyphs[first].range.location == characterRange.location ? glyphs[first].leadingEdge : 0
            return LoomLineCaret(primary: edge, secondary: edge)
        }
        if index >= NSMaxRange(glyphs[last].range) {
            let edge = index == NSMaxRange(glyphs[last].range) || index >= NSMaxRange(characterRange) && NSMaxRange(glyphs[last].range) == NSMaxRange(characterRange)
                ? glyphs[last].trailingEdge : 0
            return LoomLineCaret(primary: edge, secondary: edge)
        }
        let position = logical.orderedFirstIndex { NSMaxRange(glyphs[$0].range) > index }
        let glyph = glyphs[logical[position]]
        guard glyph.range.location <= index else { return LoomLineCaret(primary: 0, secondary: 0) }
        let isBoundary = glyph.range.location == index && position > 0
        return LoomLineCaret(primary: glyph.leadingEdge, secondary: isBoundary ? glyphs[logical[position - 1]].trailingEdge : glyph.leadingEdge)
    }

    public func character(at point: CGPoint) -> Int {
        let visible = glyphs.filter { !$0.isToken }
        guard let hit = visible.first(where: { point.x < $0.x + $0.advance }) ?? visible.last else { return characterRange.location }
        let isAfter = (point.x >= hit.x + hit.advance / 2) != hit.isRightToLeft
        return isAfter ? NSMaxRange(hit.range) : hit.range.location
    }

    public func pen(flush: CGFloat, width: CGFloat) -> CGFloat {
        max(0, (width - metrics.inkWidth) * flush)
    }

    public func glyphExtent(of range: NSRange) -> LoomLineExtent? {
        glyphs.lazy.filter { !$0.isToken && NSLocationInRange($0.range.location, range) }
            .map { LoomLineExtent(minX: $0.x, maxX: $0.x + $0.advance) }
            .reduce(nil) { $0?.union($1) ?? $1 }
    }

    public func clusters(in text: NSString) -> [LoomLineCluster] {
        glyphs.filter { !$0.isToken }.map { LoomLineCluster(location: $0.range.location, extent: LoomLineExtent(minX: $0.x, maxX: $0.x + $0.advance)) }
    }

    func truncated(maxWidth: CGFloat, reserve: CGFloat, truncation: LoomTextTruncation, token: () -> LoomClusterLine) -> (line: LoomClusterLine, truncated: Bool) {
        guard metrics.inkWidth >= maxWidth else { return (self, false) }
        let mark = token().clusters.map { cluster -> Cluster in
            var cluster = cluster
            cluster.isToken = true
            return cluster
        }
        let room = maxWidth - reserve - mark.reduce(0) { $0 + $1.advance }
        let head = truncation == .start ? 0 : Self.count(clusters, fitting: truncation == .middle ? room / 2 : room)
        let used = clusters.prefix(head).reduce(0) { $0 + $1.advance }
        let tail = truncation == .end ? 0 : min(clusters.count - head, Self.count(clusters.reversed(), fitting: room - used))
        let kept = Array(clusters.prefix(head)) + mark + Array(clusters.suffix(tail))
        return (LoomClusterLine(kept, range: characterRange, isRightToLeft: isRightToLeft), true)
    }

    static func isRightToLeft(_ clusters: [Cluster]) -> Bool {
        clusters.first { $0.direction.isStrong }?.direction == .rightToLeft
    }

    private static func count(_ clusters: [Cluster], fitting width: CGFloat) -> Int {
        var left = width
        return clusters.prefix { cluster in
            left -= cluster.advance
            return left >= 0
        }.count
    }

    private static func levels(_ clusters: [Cluster], isRightToLeft: Bool) -> [Int] {
        let base = isRightToLeft ? 1 : 0
        let end = clusters.count - clusters.reversed().prefix { $0.isWhitespace }.count
        let directions = resolvedDirections(clusters, isRightToLeft: isRightToLeft)
        func side(_ direction: Direction) -> Int { direction == .leftToRight ? base * 2 : 1 }
        var levels = [Int](repeating: base, count: clusters.count)
        var index = 0
        var previous = base
        while index < end {
            if directions[index] != .neutral {
                previous = side(directions[index])
                levels[index] = directions[index] == .number ? 2 : previous
                index += 1
                continue
            }
            let next = directions[index..<end].firstIndex { $0 != .neutral } ?? end
            let following = next < end ? side(directions[next]) : base
            for neutral in index..<next { levels[neutral] = previous == following ? previous : base }
            index = next
        }
        return levels
    }

    private static func resolvedDirections(_ clusters: [Cluster], isRightToLeft: Bool) -> [Direction] {
        var directions = clusters.map(\.direction)
        for index in directions.indices where directions[index] == .numberSeparator {
            let joinsNumbers = index > 0 && directions[index - 1] == .number && index + 1 < directions.count && directions[index + 1] == .number
            directions[index] = joinsNumbers ? .number : .neutral
        }
        var index = 0
        while index < directions.count {
            let end = directions[index...].firstIndex { $0 != .numberSign } ?? directions.count
            guard end > index else { index += 1; continue }
            let touchesNumber = index > 0 && directions[index - 1] == .number || end < directions.count && directions[end] == .number
            for sign in index..<end { directions[sign] = touchesNumber ? .number : .neutral }
            index = end
        }
        var strong = isRightToLeft ? Direction.rightToLeft : .leftToRight
        for index in directions.indices {
            if directions[index].isStrong { strong = directions[index] }
            if directions[index] == .number, strong == .leftToRight { directions[index] = .leftToRight }
        }
        return directions
    }

    private static func visualOrder(_ levels: [Int]) -> [Int] {
        var order = Array(levels.indices)
        guard let highest = levels.max(), highest > 0 else { return order }
        for level in stride(from: highest, through: 1, by: -1) {
            var start = 0
            while start < order.count {
                guard levels[order[start]] >= level else { start += 1; continue }
                let end = order[start...].firstIndex { levels[$0] < level } ?? order.count
                order[start..<end].reverse()
                start = end
            }
        }
        return order
    }
}

public struct LoomClusterBreaker {
    private let clusters: [LoomClusterLine.Cluster]
    private let breaks: [Bool]
    private let isHardBreak: [Bool]
    private let length: Int

    init(_ clusters: [LoomClusterLine.Cluster], text: String) {
        let source = text as NSString
        self.clusters = clusters
        length = source.length
        let scalars = clusters.map { Self.scalar(in: source, at: NSMaxRange($0.range) - 1) }
        isHardBreak = scalars.map { [0x0A, 0x0B, 0x0C, 0x0D, 0x85, 0x2028, 0x2029].contains($0) }
        breaks = scalars.indices.map { index in
            if clusters[index].isWhitespace { return scalars[index] != 0xA0 && scalars[index] != 0x202F }
            if scalars[index] == 0x2D, index + 1 < scalars.count, (0x30...0x39).contains(scalars[index + 1]) { return false }
            if [0x2D, 0xAD, 0x200B, 0x2010, 0x2013, 0x2014].contains(scalars[index]) { return true }
            guard index + 1 < scalars.count else { return Self.isIdeograph(scalars[index]) }
            let next = scalars[index + 1]
            return (Self.isIdeograph(scalars[index]) || Self.isIdeograph(next)) && !Self.staysWithNext(scalars[index]) && !Self.staysWithPrevious(next)
        }
    }

    public func suggestedCount(at start: Int, width: CGFloat) -> Int {
        guard width > 0, start < length else { return 0 }
        let first = index(at: start)
        var used: CGFloat = 0
        var lastBreak = first
        for index in first..<clusters.count {
            if isHardBreak[index] { return NSMaxRange(clusters[index].range) - start }
            used += clusters[index].advance
            if used > width, !clusters[index].isWhitespace {
                let end = lastBreak > first ? lastBreak : max(index, first + 1)
                return NSMaxRange(clusters[end - 1].range) - start
            }
            if breaks[index] { lastBreak = index + 1 }
        }
        return length - start
    }

    public func clusterEnd(at start: Int, width: CGFloat) -> Int {
        guard start < length else { return start }
        let first = index(at: start)
        var used: CGFloat = 0
        var end = first
        while end < clusters.count, !isHardBreak[end] {
            used += clusters[end].advance
            if used > width { break }
            end += 1
        }
        return max(start + 1, NSMaxRange(clusters[max(first, end - 1)].range)) - 1
    }

    public func line(at start: Int, count: Int, offset: Double? = nil) -> LoomClusterLine {
        let range = NSRange(location: start, length: max(0, min(count, length - start)))
        let part = Array(clusters[index(at: start)..<index(at: NSMaxRange(range))])
        return LoomClusterLine(part, range: range, isRightToLeft: LoomClusterLine.isRightToLeft(paragraph(at: start)))
    }

    public func rest(at start: Int, offset: Double? = nil) -> LoomClusterLine {
        line(at: start, count: length - start, offset: offset)
    }

    private func index(at location: Int) -> Int {
        clusters.orderedFirstIndex { NSMaxRange($0.range) > location }
    }

    private func paragraph(at location: Int) -> [LoomClusterLine.Cluster] {
        let current = index(at: location)
        let start = isHardBreak[..<current].lastIndex(of: true).map { $0 + 1 } ?? 0
        let end = isHardBreak[current...].firstIndex(of: true) ?? clusters.count
        return Array(clusters[start..<max(start, end)])
    }

    private static func scalar(in text: NSString, at index: Int) -> UInt32 {
        let unit = UInt32(text.character(at: index))
        guard unit & 0xFC00 == 0xDC00, index > 0 else { return unit }
        let lead = UInt32(text.character(at: index - 1))
        return lead & 0xFC00 == 0xD800 ? 0x10000 + (lead & 0x3FF) << 10 + unit & 0x3FF : unit
    }

    private static func staysWithNext(_ scalar: UInt32) -> Bool {
        if joiners.contains(scalar) { return true }
        let category = Unicode.Scalar(scalar)?.properties.generalCategory
        return category == .openPunctuation || category == .initialPunctuation
    }

    private static func staysWithPrevious(_ scalar: UInt32) -> Bool {
        if joiners.contains(scalar) || nonstarters.contains(scalar) { return true }
        let category = Unicode.Scalar(scalar)?.properties.generalCategory
        return category == .closePunctuation || category == .finalPunctuation
    }

    private static let joiners: Set<UInt32> = [0xA0, 0x202F, 0x2060, 0xFEFF]
    private static let nonstarters: Set<UInt32> = [
        0x21, 0x2C, 0x2E, 0x3A, 0x3B, 0x3F, 0x2025, 0x2026, 0x3001, 0x3002, 0x3005, 0x309D, 0x309E, 0x30FB, 0x30FD, 0x30FE,
        0xFF01, 0xFF0C, 0xFF0E, 0xFF1A, 0xFF1B, 0xFF1F,
    ]

    private static func isIdeograph(_ scalar: UInt32) -> Bool {
        (0x3040...0x30FF).contains(scalar) || (0x3400...0x4DBF).contains(scalar) || (0x4E00...0x9FFF).contains(scalar)
            || (0xF900...0xFAFF).contains(scalar) || (0x20000...0x3FFFF).contains(scalar)
    }
}

public struct LoomClusterText {
    public struct Run {
        public let text: String
        public let style: LoomClusterStyle

        public init(_ text: String, style: LoomClusterStyle) {
            self.text = text
            self.style = style
        }
    }

    public let string: String
    public let length: Int
    private let runs: [(range: NSRange, style: LoomClusterStyle)]
    private let shaper: LoomTextShaper

    public init(_ runs: [Run], shaper: LoomTextShaper) {
        self.shaper = shaper
        string = runs.map(\.text).joined()
        var location = 0
        self.runs = runs.compactMap { run in
            let range = NSRange(location: location, length: run.text.utf16.count)
            location += range.length
            return range.length > 0 ? (range, run.style) : nil
        }
        length = location
    }

    public var firstFont: LoomFont? { runs.first?.style.font }

    public func breaker() -> LoomClusterBreaker {
        let source = string as NSString
        var clusters: [LoomClusterLine.Cluster] = []
        for run in runs {
            for cluster in shaper.clusters(of: source.substring(with: run.range), font: run.style.font, kern: run.style.kern) {
                let range = NSRange(location: run.range.location + cluster.range.location, length: cluster.range.length)
                let text = source.substring(with: range)
                let isWhitespace = text.unicodeScalars.allSatisfy(\.properties.isWhitespace)
                clusters.append(.init(range: range, advance: cluster.advance,
                                      direction: Self.direction(of: text, isRightToLeft: cluster.rightToLeft),
                                      isWhitespace: isWhitespace, style: run.style))
            }
        }
        return LoomClusterBreaker(clusters, text: string)
    }

    private static func direction(of text: String, isRightToLeft: Bool) -> LoomClusterLine.Direction {
        if text.unicodeScalars.contains(where: \.properties.isAlphabetic) { return isRightToLeft ? .rightToLeft : .leftToRight }
        if text.unicodeScalars.contains(where: { $0.properties.numericType != nil }) { return .number }
        if ["+", "-", ",", ".", "/", ":", "\u{A0}"].contains(text) { return .numberSeparator }
        if text == "#" || text == "%" || text == "°" || text.unicodeScalars.first?.properties.generalCategory == .currencySymbol { return .numberSign }
        return .neutral
    }

    public func mark(_ text: String, font: LoomFont, color: LoomColor) -> LoomClusterLine {
        LoomClusterText([Run(text, style: LoomClusterStyle(font: font, color: color))], shaper: shaper).breaker().rest(at: 0)
    }

    public func style(at location: Int, effectiveRange: inout NSRange) -> LoomClusterStyle? {
        guard let run = runs.first(where: { NSLocationInRange(location, $0.range) }) else { return nil }
        effectiveRange = run.range
        return run.style
    }

    public func forEachStyle(in range: NSRange, _ body: (NSRange, LoomClusterStyle) -> Void) {
        for run in runs {
            let part = NSIntersectionRange(run.range, range)
            if part.length > 0 { body(part, run.style) }
        }
    }
}

#if !(canImport(AppKit) && canImport(CoreText))
public typealias LoomShapedLine = LoomClusterLine
public typealias LoomLineTruncation = LoomTextTruncation

extension LoomClusterBreaker: LoomLineBreaking {
    public func truncated(_ line: LoomClusterLine, maxWidth: CGFloat, reserve: CGFloat, truncation: LoomTextTruncation,
                          token: () -> LoomClusterLine) -> (line: LoomClusterLine, truncated: Bool) {
        line.truncated(maxWidth: maxWidth, reserve: reserve, truncation: truncation, token: token)
    }
}

extension LoomClusterText: LoomParagraphText {
    public func lineBreaker(offset: Double) -> LoomLineBreaking { breaker() }
    public func ellipsis(font: LoomFont, color: LoomColor) -> LoomClusterLine { mark("…", font: font, color: color) }

    public func foregroundColor(at location: Int, effectiveRange: inout NSRange) -> LoomColor? {
        style(at: location, effectiveRange: &effectiveRange)?.color
    }

    public func forEachDecorationRun(in range: NSRange, _ body: (NSRange, LoomDecorationRun) -> Void) {
        forEachStyle(in: range) { range, style in
            body(range, LoomDecorationRun(font: style.font, color: style.color, strikethrough: style.strikethrough, underline: style.underline))
        }
    }
}
#endif
