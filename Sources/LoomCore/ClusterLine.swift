import CLoomBridge
import Foundation
import LoomBridge
import LoomGeometry

public struct LoomGlyphCluster: Equatable {
    public let range: NSRange
    public let advance: CGFloat
    public let hasColor: Bool

    public init(range: NSRange, advance: CGFloat, hasColor: Bool = false) {
        self.range = range
        self.advance = advance
        self.hasColor = hasColor
    }
}

public typealias LoomReadingPart = LoomBidiPart

extension LoomBidiPart: @retroactive Equatable {
    public static func == (lhs: Self, rhs: Self) -> Bool {
        (lhs.end, lhs.level, lhs.paragraph) == (rhs.end, rhs.level, rhs.paragraph)
    }
}

public protocol LoomTextShaper: AnyObject {
    func clusters(of text: String, style: LoomClusterStyle) -> [LoomGlyphCluster]
    func lineBreaks(in text: String) -> [Int]?
    func readingParts(of text: String) -> [LoomReadingPart]
    func mask(of text: String, font: LoomFont, scale: CGFloat, x: CGFloat) -> LoomTextMask?
    func face(of font: LoomFont) -> LoomShapedFace?
}

public struct LoomShapedFace {
    public let family: String
    public let size: Double
    public let weight: Double
    public let flags: UInt32
    public let features: String

    public init(family: String, size: Double, weight: Double, flags: UInt32, features: String) {
        (self.family, self.size, self.weight, self.flags, self.features) = (family, size, weight, flags, features)
    }
}

public struct LoomTextMask {
    public let x: Int
    public let y: Int
    public let width: Int
    public let height: Int
    public let bytes: [UInt8]

    public init(x: Int, y: Int, width: Int, height: Int, bytes: [UInt8]) {
        (self.x, self.y, self.width, self.height, self.bytes) = (x, y, width, height, bytes)
    }
}

extension LoomTextShaper {
    public func lineBreaks(in text: String) -> [Int]? { nil }
    public func readingParts(of text: String) -> [LoomReadingPart] { LoomEstimatedTextShaper.readingParts(of: text) }
    public func mask(of text: String, font: LoomFont, scale: CGFloat, x: CGFloat) -> LoomTextMask? { nil }
    public func face(of font: LoomFont) -> LoomShapedFace? { nil }
}

public struct LoomClusterStyle {
    public var font: LoomFont
    public var color: LoomColor?
    public var kern: CGFloat
    public var strikethrough: Bool
    public var underline: Bool
    public var face = 0
    package var isToken = false
    public var attachment: CGFloat?
    public var gap: CGFloat = 0

    public init(font: LoomFont, color: LoomColor? = nil, kern: CGFloat = 0, strikethrough: Bool = false, underline: Bool = false) {
        self.font = font
        self.color = color
        self.kern = kern
        self.strikethrough = strikethrough
        self.underline = underline
    }

    func shapes(like other: Self) -> Bool {
        font === other.font && kern == other.kern && face == other.face && attachment == nil && other.attachment == nil
    }

    func spaces(like other: Self) -> Bool {
        font === other.font && kern == other.kern && face == other.face && attachment == other.attachment && gap == other.gap
    }
}

public final class LoomClusterLine: LoomLineGeometry {
    public struct Glyphs {
        public fileprivate(set) var range: NSRange
        public let x: CGFloat
        public let advance: CGFloat
        public let isRightToLeft: Bool
        public let isToken: Bool
        public let hasColor: Bool
        public let style: LoomClusterStyle
    }

    public let characterRange: NSRange
    public let metrics: LoomLineMetrics
    public private(set) var glyphs: [Glyphs]
    public let cut: Range<Int>?
    public let containsRightToLeft: Bool
    public let startsRightToLeft: Bool
    private let row: LoomLabelRow
    private let directions: [LoomLabelRun]
    fileprivate let styles: [LoomClusterStyle]
    fileprivate let breaker: LoomClusterBreaker
    fileprivate let shift: Int
    private let mark: LoomClusterLine?

    fileprivate init(_ row: LoomLabelRow, placed: [LoomPlacedGlyph], runs: [LoomLabelRun], styles: [LoomClusterStyle], breaker: LoomClusterBreaker,
                     shift: Int = 0, mark: LoomClusterLine? = nil) {
        (self.row, directions, self.styles, self.breaker, self.shift, self.mark) = (row, runs, styles, breaker, shift, mark)
        characterRange = NSRange(location: row.location, length: row.length)
        metrics = row.metrics
        cut = row.cut
        containsRightToLeft = row.containsRTL
        startsRightToLeft = row.startsRTL
        glyphs = placed.map {
            Glyphs(range: NSRange(location: $0.location, length: $0.length), x: $0.x, advance: $0.advance, isRightToLeft: $0.isRightToLeft,
                   isToken: $0.isToken, hasColor: $0.hasColor, style: styles[$0.style])
        }
    }

    public func moved(by delta: Int) -> LoomClusterLine {
        guard delta != 0 else { return self }
        var row = row, runs = directions
        row.location += delta
        for index in runs.indices { runs[index].location += delta }
        let line = LoomClusterLine(row, placed: [], runs: runs, styles: styles, breaker: breaker, shift: shift + delta, mark: mark)
        line.glyphs = glyphs
        for index in line.glyphs.indices { line.glyphs[index].range.location += delta }
        return line
    }

    public var typographicBounds: LoomLineMetrics { metrics }
    public var mixesDirections: Bool { containsRightToLeft && glyphs.contains { !$0.isRightToLeft } }
    public var glyphCount: Int { glyphs.count }

    public var directionRuns: [LoomLineRun] {
        directions.map {
            LoomLineRun(range: NSRange(location: $0.location, length: $0.length), extent: LoomLineExtent(minX: $0.min, maxX: $0.max),
                        isRightToLeft: $0.isRightToLeft, isToken: $0.isToken)
        }
    }

    public var contextColorStart: Int? { glyphs.first { $0.style.color == nil }?.range.location }

    private var name: LoomLineName {
        LoomLineName(start: row.location - shift, length: row.length, room: row.room, mark: mark?.breaker.id ?? 0,
                     markStart: mark.map { $0.row.location - $0.shift } ?? 0, markLength: mark?.row.length ?? 0, truncation: row.truncation, cut: row.isCut)
    }

    private func question(_ range: NSRange, ink: Bool) -> LoomSpotAsk {
        LoomSpotAsk(line: name, location: range.location - shift, length: range.length, ink: ink)
    }

    private func spot(_ range: NSRange, ink: Bool) -> Spot {
        var ask = question(range, ink: ink), spot = LoomLabelSpot()
        _ = breaker.call { loom_label_spots($0, &ask, &spot, 1) }
        return spot
    }

    public func caret(at index: Int) -> LoomLineCaret { spot(NSRange(location: index, length: 0), ink: false).start }

    public func character(at point: CGPoint) -> Int { hit(at: point.x).character }

    package func glyphIndex(at x: CGFloat) -> Int? { hit(at: x).glyph }

    package func hit(at x: CGFloat) -> (character: Int, glyph: Int?) {
        let hit = breaker.call { loom_label_character($0, name, Double(x), characterRange.location - shift) }
        return (hit.character + shift, hit.found ? hit.location + shift : nil)
    }

    public func pen(flush: CGFloat, width: CGFloat) -> CGFloat {
        max(0, (width - metrics.inkWidth) * flush)
    }

    public func glyphExtent(of range: NSRange) -> LoomLineExtent? { spot(range, ink: true).ink }

    package static func spots(_ asks: [(line: LoomClusterLine, range: NSRange, ink: Bool)]) -> [Spot] {
        var result: [Spot] = [], rest = asks[...]
        result.reserveCapacity(asks.count)
        while let breaker = rest.first?.line.breaker {
            let questions = rest.prefix { $0.line.breaker.id == breaker.id }.map { $0.line.question($0.range, ink: $0.ink) }
            var spots = [LoomLabelSpot](repeating: LoomLabelSpot(), count: questions.count)
            _ = breaker.call { loom_label_spots($0, questions, &spots, spots.count) }
            result += spots
            rest = rest.dropFirst(questions.count)
        }
        return result
    }

    package static func inked(_ asks: [(line: LoomClusterLine, ranges: [NSRange])]) -> [Spot] {
        spots(asks.flatMap { line, ranges in ranges.map { (line, $0, true) } })
    }

    func fitted(in width: CGFloat, reserve: CGFloat = 0, truncation: LoomTextTruncation, token: () -> LoomClusterLine,
                unfitted: (LoomClusterLine) -> LoomClusterLine?) -> LoomClusterLine? {
        guard metrics.inkWidth > width else { return self }
        let mark = token(), room = width - reserve
        return mark.metrics.width > room ? unfitted(mark) : cut(to: room, truncation: truncation, mark: mark)
    }

    func truncated(maxWidth: CGFloat, reserve: CGFloat, truncation: LoomTextTruncation, token: () -> LoomClusterLine) -> (line: LoomClusterLine, truncated: Bool) {
        let line = fitted(in: maxWidth, reserve: reserve, truncation: truncation, token: token) { cut(to: maxWidth - reserve, truncation: truncation, mark: $0) } ?? self
        return (line, line !== self)
    }

    public func truncated(to width: CGFloat, token: LoomClusterLine) -> LoomClusterLine? { fitted(in: width, truncation: .end, token: { token }) { _ in nil } }

    func cut(to width: CGFloat, truncation: LoomTextTruncation, mark: LoomClusterLine) -> LoomClusterLine {
        var ask = LoomLabelAsk()
        (ask.start, ask.length, ask.width, ask.truncation) = (characterRange.location - shift, characterRange.length, Double(width), truncation.rawValue)
        let laid = breaker.lay(ask, rows: 1, places: characterRange.length + mark.characterRange.length) { _, _ in mark }
        return laid?.lines.first?.moved(by: shift) ?? self
    }
}

extension LoomClusterLine { package typealias Spot = LoomLabelSpot }

extension LoomLabelSpot {
    package var start: LoomLineCaret { LoomLineCaret(primary: from.primary, secondary: from.secondary) }
    package var end: LoomLineCaret { LoomLineCaret(primary: to.primary, secondary: to.secondary) }
    package var ink: LoomLineExtent? { extent.found ? LoomLineExtent(minX: extent.min, maxX: extent.max) : nil }
}

private extension LoomLabelRow {
    var metrics: LoomLineMetrics {
        LoomLineMetrics(width: CGFloat(width), trailingWhitespace: CGFloat(trailing), ascent: CGFloat(ascent), descent: CGFloat(descent), leading: CGFloat(leading))
    }

    var cut: Range<Int>? { isCut ? cutStart..<cutEnd : nil }
}

public struct LoomClusterBreaker {
    private final class Held {
        let object: LoomBridgeObject?
        let text: LoomClusterText
        let source: NSString
        let seam: Int

        init(_ object: LoomBridgeObject?, _ text: LoomClusterText, _ source: NSString, seam: Int) {
            (self.object, self.text, self.source, self.seam) = (object, text, source, seam)
        }
    }

    private let held: Held
    private var text: LoomClusterText { held.text }
    var source: NSString { held.source }
    private let containsTabs: Bool
    public let length: Int

    fileprivate init(_ text: LoomClusterText, lineBreaks: [Int]?, parts: [LoomReadingPart], earlier: LoomClusterBreaker?) {
        let source = text.string as NSString
        length = source.length
        let common = earlier.map { text.commonRuns(with: $0.text) } ?? 0
        let start = lineBreaks == nil ? 0 : earlier.map { text.unchangedLength(since: $0.text, common: common) } ?? 0
        let seam = earlier?.held.seam ?? 0
        let same = seam > 0 ? earlier.map { text.sameLength(as: $0.text, common: common) } ?? 0 : 0
        let first = seam > 8 && seam + 2 <= same ? min(start, seam - 8) : 0
        var units = [unichar](repeating: 0, count: length - first)
        source.getCharacters(&units, range: NSRange(location: first, length: units.count))
        let letters = text.letters(in: NSRange(location: start, length: source.length - start), source: source)
        let fallback: [LoomBreakScalar] = lineBreaks == nil ? letters.map { letter in
            let scalar = Self.scalar(in: units, at: letter.location + letter.length - 1)
            switch Unicode.Scalar(scalar)?.properties.generalCategory {
            case .openPunctuation?, .initialPunctuation?: return LoomBreakScalar(value: scalar, opens: true, closes: false)
            case .closePunctuation?, .finalPunctuation?: return LoomBreakScalar(value: scalar, opens: false, closes: true)
            default: return LoomBreakScalar(value: scalar, opens: false, closes: false)
            }
        } : []
        let spans = text.spans, looks = text.looks
        let opened = withExtendedLifetime(earlier?.held) {
            loom_label_open(earlier?.held.object?.id ?? 0, start, same, first, units, units.count, letters, letters.count, spans, spans.count, looks, looks.count,
                            lineBreaks ?? [], lineBreaks?.count ?? 0, fallback, fallback.count, parts, parts.count)
        }
        held = Held(try? LoomBridgeObject(LoomBridgeAnswer(id: opened.id, length: 1, state: LOOM_BRIDGE_DONE)), text, source, seam: opened.seam)
        containsTabs = opened.tabs
    }

    fileprivate func call<R>(_ body: (UInt64) -> R) -> R { held.object?.use(body) ?? body(0) }

    fileprivate var id: UInt64 { held.object?.id ?? 0 }

    private func paragraph(at start: Int) -> (contentsEnd: Int, end: Int) {
        let end = start + max(1, suggestedCount(at: start, width: .infinity))
        var contentsEnd = min(end, length)
        while contentsEnd > start, Unicode.Scalar(source.character(at: contentsEnd - 1)).map(CharacterSet.newlines.contains) == true { contentsEnd -= 1 }
        return (contentsEnd, end)
    }

    public func suggestedCount(at start: Int, width: CGFloat) -> Int {
        breakLine(at: start, width: width, wraps: true).length
    }

    public func clusterEnd(at start: Int, width: CGFloat) -> Int {
        start + max(0, breakLine(at: start, width: width, wraps: false).length - 1)
    }

    private func breakLine(at start: Int, width: CGFloat, wraps: Bool) -> LoomLabelLine {
        var question = LoomLineQuestion(start: start, width: width, count: 0, covered: 0, limit: 0, wraps: wraps, exact: false, reshaped: false)
        var letters: [LoomLabelLetter] = []
        while true {
            let found = call { loom_label_line($0, question, letters, letters.count, nil, nil, 0, nil, 0) }
            guard found.reshape else { return found }
            letters = text.letters(in: NSRange(location: start, length: found.length), source: source)
            (question.reshaped, question.covered, question.limit) = (true, found.length, found.end)
        }
    }

    public func line(at start: Int, count: Int, offset: Double? = nil) -> LoomClusterLine {
        let room = max(0, min(count, length - start))
        var row = LoomLabelRow()
        var placed = [LoomPlacedGlyph](repeating: LoomPlacedGlyph(), count: room)
        var runs = [LoomLabelRun](repeating: LoomLabelRun(), count: room)
        var question = LoomLineQuestion(start: start, width: 0, count: count, covered: 0, limit: 0, wraps: false, exact: true, reshaped: false)
        var letters: [LoomLabelLetter] = []
        while true {
            let found = call { loom_label_line($0, question, letters, letters.count, &row, &placed, room, &runs, room) }
            guard found.reshape, !question.reshaped else { break }
            letters = text.letters(in: NSRange(location: start, length: found.length), source: source)
            question.reshaped = true
        }
        placed.removeLast(max(0, room - row.glyphs))
        runs.removeLast(max(0, room - row.runs))
        return LoomClusterLine(row, placed: placed, runs: runs, styles: text.styles, breaker: self)
    }

    func lay(_ ask: LoomLabelAsk, rows: Int, places: Int, mark: (_ at: Int, _ styled: Bool) -> LoomClusterLine) -> (answer: LoomLabelLay, rows: ArraySlice<LoomLabelRow>, lines: [LoomClusterLine])? {
        var rows = [LoomLabelRow](repeating: LoomLabelRow(), count: rows)
        var placed = [LoomPlacedGlyph](repeating: LoomPlacedGlyph(), count: places)
        var runs = [LoomLabelRun](repeating: LoomLabelRun(), count: places)
        var wanted = NSRange(), letters: [LoomLabelLetter] = []
        var marked: LoomClusterLine?
        var answer = LoomLabelLay()
        while true {
            let held = LoomLabelMark(id: marked?.breaker.id ?? 0, start: marked.map { $0.characterRange.location - $0.shift } ?? 0, length: marked?.characterRange.length ?? 0)
            answer = call { loom_label_lay($0, ask, held, wanted.location, wanted.length, letters, letters.count, &rows, rows.count, &placed, placed.count, &runs, runs.count) }
            let next = NSRange(location: answer.wantedStart, length: answer.wantedLength)
            if next.length > 0, next != wanted {
                wanted = next
                letters = text.letters(in: next, source: source)
            } else if answer.wantsMark, marked == nil {
                marked = mark(answer.markAt, answer.markStyled)
            } else if answer.isShort {
                rows = [LoomLabelRow](repeating: LoomLabelRow(), count: answer.lines)
                placed = [LoomPlacedGlyph](repeating: LoomPlacedGlyph(), count: answer.glyphs)
                runs = [LoomLabelRun](repeating: LoomLabelRun(), count: answer.runs)
            } else {
                break
            }
        }
        guard answer.laid else { return nil }
        let styles = text.styles + (marked?.styles ?? [])
        var glyph = 0, run = 0
        let found = rows.prefix(answer.lines)
        return (answer, found, found.map { row in
            defer { (glyph, run) = (glyph + row.glyphs, run + row.runs) }
            return LoomClusterLine(row, placed: Array(placed[glyph..<glyph + row.glyphs]), runs: Array(runs[run..<run + row.runs]), styles: styles, breaker: self, mark: row.isCut ? marked : nil)
        })
    }

    public func rest(at start: Int, offset: Double? = nil) -> LoomClusterLine {
        line(at: start, count: length - start, offset: offset)
    }

    public func lastLine(at start: Int, count: Int, width: CGFloat, truncation: LoomTextTruncation, token: () -> LoomClusterLine) -> (line: LoomClusterLine, source: LoomClusterLine) {
        let source = rest(at: start)
        if truncation == .end, start < length {
            let (contentsEnd, end) = paragraph(at: start)
            if contentsEnd < end, end < length {
                let paragraph = line(at: start, count: contentsEnd - start), mark = token()
                return (paragraph.cut(to: min(width, ceil(paragraph.metrics.width + mark.metrics.width)), truncation: .end, mark: mark), source)
            }
        }
        return (source.fitted(in: width, truncation: truncation, token: token) { _ in line(at: start, count: count) } ?? source, source)
    }

    private static func scalar(in units: [UInt16], at index: Int) -> UInt32 {
        let unit = UInt32(units[index])
        guard unit & 0xFC00 == 0xDC00, index > 0 else { return unit }
        let lead = UInt32(units[index - 1])
        return lead & 0xFC00 == 0xD800 ? 0x10000 + (lead & 0x3FF) << 10 + unit & 0x3FF : unit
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
    fileprivate let styles: [LoomClusterStyle]
    private let runs: [(range: NSRange, text: String)]
    private let shaper: LoomTextShaper

    public init(_ runs: [Run], shaper: LoomTextShaper) {
        self.shaper = shaper
        string = runs.count == 1 ? runs[0].text : runs.map(\.text).joined()
        let runs = runs.filter { !$0.text.isEmpty }
        var location = 0
        self.runs = runs.map { run in
            let range = NSRange(location: location, length: run.text.utf16.count)
            location += range.length
            return (range, run.text)
        }
        styles = runs.map(\.style)
        length = location
    }

    public var firstFont: LoomFont? { styles.first?.font }

    public func breaker(growing earlier: LoomClusterBreaker? = nil) -> LoomClusterBreaker {
        LoomClusterBreaker(self, lineBreaks: shaper.lineBreaks(in: string), parts: shaper.readingParts(of: string), earlier: earlier)
    }

    fileprivate func commonRuns(with earlier: LoomClusterText) -> Int {
        zip(runs, earlier.runs).lazy.prefix { $0.text.utf8.elementsEqual($1.text.utf8) }.reduce(0) { count, _ in count + 1 }
    }

    fileprivate func unchangedLength(since earlier: LoomClusterText, common: Int) -> Int {
        guard shaper === earlier.shaper else { return 0 }
        var same = 0
        while same < common, styles[same].spaces(like: earlier.styles[same]) { same += 1 }
        while same > 0, joinsPrevious(same) || earlier.joinsPrevious(same) { same -= 1 }
        return same == 0 ? 0 : NSMaxRange(runs[same - 1].range)
    }

    fileprivate func sameLength(as earlier: LoomClusterText, common: Int) -> Int {
        let length = common == 0 ? 0 : NSMaxRange(runs[common - 1].range)
        guard common < min(runs.count, earlier.runs.count) else { return length }
        let (new, old) = (runs[common], earlier.runs[common])
        guard !new.text.utf8.starts(with: old.text.utf8) else { return length + old.range.length }
        return zip(new.text.utf16, old.text.utf16).lazy.prefix { $0 == $1 }.reduce(length) { count, _ in count + 1 }
    }

    private func joinsPrevious(_ run: Int) -> Bool {
        run < runs.count && styles[run].shapes(like: styles[run - 1])
    }

    fileprivate var spans: [LoomLabelSpan] {
        runs.indices.map { LoomLabelSpan(end: NSMaxRange(runs[$0].range), style: $0) }
    }

    fileprivate var looks: [LoomLabelLook] {
        var alike = 0
        return styles.enumerated().map { index, style in
            if index > 0, !style.shapes(like: styles[index - 1]) { alike = index }
            return LoomLabelLook(ascent: Double(style.font.ascender), descent: Double(-style.font.descender), leading: Double(style.font.leading),
                                 gap: Double(style.gap), alike: alike, attached: style.attachment != nil, token: style.isToken)
        }
    }

    private func text(of runs: ClosedRange<Int>, in range: NSRange, source: NSString) -> String {
        guard range.location == self.runs[runs.lowerBound].range.location, NSMaxRange(range) == NSMaxRange(self.runs[runs.upperBound].range) else {
            return source.substring(with: range)
        }
        return runs.count == 1 ? self.runs[runs.lowerBound].text : self.runs[runs].map(\.text).joined()
    }

    fileprivate func letters(in selection: NSRange, source: NSString) -> [LoomLabelLetter] {
        let selected = selection.length == length ? string : source.substring(with: selection)
        var letters: [LoomLabelLetter] = []
        letters.reserveCapacity(selection.length)
        var first = selection.location == 0 ? 0 : runs.prefixEnd { NSMaxRange($0.range) <= selection.location }
        while first < runs.count, runs[first].range.location < NSMaxRange(selection) {
            let style = styles[first]
            var last = first
            if let width = style.attachment {
                let range = NSIntersectionRange(selection, runs[first].range)
                letters.append(LoomLabelLetter(location: range.location, length: range.length, advance: Double(width), hasColor: false))
                first += 1
                continue
            }
            while last + 1 < runs.count, runs[last + 1].range.location < NSMaxRange(selection), styles[last + 1].shapes(like: style) { last += 1 }
            let range = NSIntersectionRange(selection, NSUnionRange(runs[first].range, runs[last].range))
            for cluster in shaper.clusters(of: range == selection ? selected : text(of: first...last, in: range, source: source), style: style) {
                letters.append(LoomLabelLetter(location: range.location + cluster.range.location, length: cluster.range.length,
                                               advance: Double(cluster.advance), hasColor: cluster.hasColor))
            }
            first = last + 1
        }
        return letters
    }

    public func mark(_ text: String, font: LoomFont, color: LoomColor) -> LoomClusterLine {
        LoomClusterText([Run(text, style: LoomClusterStyle(font: font, color: color))], shaper: shaper).breaker().rest(at: 0)
    }

    func mark(_ text: String, style: LoomClusterStyle) -> LoomClusterLine {
        LoomClusterText([Run(text, style: style)], shaper: shaper).breaker().rest(at: 0)
    }

    public func style(at location: Int, effectiveRange: inout NSRange) -> LoomClusterStyle? {
        guard let run = runs.firstIndex(where: { NSLocationInRange(location, $0.range) }) else { return nil }
        effectiveRange = runs[run].range
        return styles[run]
    }

    public func forEachStyle(in range: NSRange, _ body: (NSRange, LoomClusterStyle) -> Void) {
        for (run, style) in zip(runs, styles) {
            let part = NSIntersectionRange(run.range, range)
            if part.length > 0 { body(part, style) }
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
