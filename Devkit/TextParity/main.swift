import Foundation
#if canImport(CoreText)
import CoreText
import CoreGraphics
#endif

// Reproducible capture instructions:
//
// Core Text (macOS):
//   swift Devkit/TextParity/main.swift --capture-coretext > /tmp/coretext-runs.json
//   Uses CTLineCreateWithAttributedString / CTRunGetAdvances / CTLineGetOffsetForStringIndex
//   for each canonical test case in UTF-16 code units, recording baseline (ascent - descent
//   reference origin y = 0), line width, per-run font + fallback status, cluster advances,
//   and caret offsets at each grapheme/cluster boundary.
//
// GPUI (cross-platform):
//   Record the matching run from GPUI's TextSystem.shape_line / layout_line for the same
//   (text, font, fontSize, locale, maxWidth, scale) with offsetEncoding = "utf8", storing
//   each shaped run's byte range, resolved font name, isFallback flag, advances, and caret
//   offsets at each cluster boundary. Run `swift Devkit/TextParity/main.swift --capture-instructions`
//   to print the exact JSON schema.

private let requiredCategories: [String] = [
    "latin_ligature",
    "combining_marks",
    "rtl",
    "joined_emoji",
]

private enum OffsetEncoding: String, Codable {
    case utf8
    case utf16
}

private struct Tolerances: Codable {
    let baseline: Double
    let width: Double
    let advance: Double
    let caret: Double
}

private struct RecordedRunSegment: Codable {
    let start: Int
    let end: Int
    let font: String
    let isFallback: Bool
    let isRTL: Bool
    let glyphCount: Int
}

private struct RecordedSide: Codable {
    let backend: String
    let source: String
    let offsetEncoding: OffsetEncoding
    let baseline: Double
    let width: Double
    let boundaries: [Int]
    let advances: [Double]
    let caretOffsets: [Double]
    let segments: [RecordedRunSegment]
}

private struct ParityCase: Codable {
    let id: String
    let category: String
    let text: String
    let font: String
    let fontSize: Double
    let locale: String
    let maxWidth: Double
    let scale: Double
    let coreText: RecordedSide
    let gpui: RecordedSide
}

private struct FixtureFile: Codable {
    let schemaVersion: Int
    let tolerances: Tolerances
    let cases: [ParityCase]
}

private struct ParityError: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}

private struct NormalizedSide {
    let backend: String
    let source: String
    let baseline: Double
    let width: Double
    let scalarBoundaries: [Int]
    let advances: [Double]
    let caretOffsets: [Double]
    let segments: [(startScalar: Int, endScalar: Int, font: String, isFallback: Bool, isRTL: Bool, glyphCount: Int)]

    var fallbackFonts: [String] {
        var seen = Set<String>()
        var result: [String] = []
        for seg in segments where seg.isFallback {
            if seen.insert(seg.font).inserted {
                result.append(seg.font)
            }
        }
        return result
    }
}

private func buildBoundaryMap(for text: String, encoding: OffsetEncoding) -> [Int: Int] {
    var map: [Int: Int] = [:]
    var scalarIndex = 0
    switch encoding {
    case .utf8:
        var unitOffset = 0
        map[0] = 0
        for scalar in text.unicodeScalars {
            unitOffset += scalar.utf8.count
            scalarIndex += 1
            map[unitOffset] = scalarIndex
        }
    case .utf16:
        var unitOffset = 0
        map[0] = 0
        for scalar in text.unicodeScalars {
            unitOffset += scalar.utf16.count
            scalarIndex += 1
            map[unitOffset] = scalarIndex
        }
    }
    return map
}

private func codeUnitLength(of text: String, encoding: OffsetEncoding) -> Int {
    switch encoding {
    case .utf8: return text.utf8.count
    case .utf16: return text.utf16.count
    }
}

private func normalizeOffset(
    _ offset: Int,
    label: String,
    text: String,
    encoding: OffsetEncoding,
    map: [Int: Int]
) throws -> Int {
    let maxUnits = codeUnitLength(of: text, encoding: encoding)
    guard offset >= 0, offset <= maxUnits else {
        throw ParityError("\(label): offset \(offset) out of bounds for \(encoding.rawValue) length \(maxUnits)")
    }
    guard let scalar = map[offset] else {
        throw ParityError("\(label): offset \(offset) does not lie on a valid \(encoding.rawValue) Unicode scalar boundary")
    }
    return scalar
}

private func normalizeSide(_ side: RecordedSide, for text: String, caseId: String) throws -> NormalizedSide {
    let ctx = "\(caseId).\(side.backend)"
    guard !side.segments.isEmpty else {
        throw ParityError("\(ctx): segments must not be empty")
    }
    guard !side.boundaries.isEmpty else {
        throw ParityError("\(ctx): boundaries must not be empty")
    }
    guard side.boundaries.count >= 2 else {
        throw ParityError("\(ctx): boundaries must contain at least start and end offsets")
    }
    guard side.advances.count == side.boundaries.count - 1 else {
        throw ParityError("\(ctx): expected \(side.boundaries.count - 1) advances for \(side.boundaries.count) boundaries, got \(side.advances.count)")
    }
    guard side.caretOffsets.count == side.boundaries.count else {
        throw ParityError("\(ctx): expected \(side.boundaries.count) caretOffsets for \(side.boundaries.count) boundaries, got \(side.caretOffsets.count)")
    }
    guard side.baseline.isFinite, side.width.isFinite, side.width >= 0 else {
        throw ParityError("\(ctx): invalid baseline/width (\(side.baseline), \(side.width))")
    }
    for (i, a) in side.advances.enumerated() where !a.isFinite {
        throw ParityError("\(ctx): non-finite advance at index \(i)")
    }
    for (i, c) in side.caretOffsets.enumerated() where !c.isFinite {
        throw ParityError("\(ctx): non-finite caret offset at index \(i)")
    }

    let map = buildBoundaryMap(for: text, encoding: side.offsetEncoding)
    var scalarBoundaries: [Int] = []
    scalarBoundaries.reserveCapacity(side.boundaries.count)
    for (i, b) in side.boundaries.enumerated() {
        let s = try normalizeOffset(b, label: "\(ctx).boundaries[\(i)]", text: text, encoding: side.offsetEncoding, map: map)
        if let prev = scalarBoundaries.last, s <= prev {
            throw ParityError("\(ctx): boundaries must be strictly increasing at index \(i) (scalar \(prev) -> \(s))")
        }
        scalarBoundaries.append(s)
    }

    let totalScalars = text.unicodeScalars.count
    guard scalarBoundaries.first == 0, scalarBoundaries.last == totalScalars else {
        throw ParityError("\(ctx): boundaries must span full text [0, \(totalScalars)], got [\(scalarBoundaries.first ?? -1), \(scalarBoundaries.last ?? -1)]")
    }

    var normSegments: [(Int, Int, String, Bool, Bool, Int)] = []
    normSegments.reserveCapacity(side.segments.count)
    for (i, seg) in side.segments.enumerated() {
        let start = try normalizeOffset(seg.start, label: "\(ctx).segments[\(i)].start", text: text, encoding: side.offsetEncoding, map: map)
        let end = try normalizeOffset(seg.end, label: "\(ctx).segments[\(i)].end", text: text, encoding: side.offsetEncoding, map: map)
        guard end > start else {
            throw ParityError("\(ctx).segments[\(i)]: empty or inverted range (\(start)...\(end))")
        }
        guard !seg.font.isEmpty else {
            throw ParityError("\(ctx).segments[\(i)]: font name must not be empty")
        }
        guard seg.glyphCount > 0 else {
            throw ParityError("\(ctx).segments[\(i)]: glyphCount must be > 0")
        }
        normSegments.append((start, end, seg.font, seg.isFallback, seg.isRTL, seg.glyphCount))
    }

    return NormalizedSide(
        backend: side.backend,
        source: side.source,
        baseline: side.baseline,
        width: side.width,
        scalarBoundaries: scalarBoundaries,
        advances: side.advances,
        caretOffsets: side.caretOffsets,
        segments: normSegments
    )
}

private struct CaseComparison {
    let id: String
    let category: String
    let passed: Bool
    let lines: [String]
}

private func compareCase(_ c: ParityCase, tolerances: Tolerances) throws -> CaseComparison {
    guard !c.text.isEmpty else {
        throw ParityError("\(c.id): text must not be empty")
    }
    guard c.fontSize.isFinite, c.fontSize > 0, c.maxWidth.isFinite, c.maxWidth > 0, c.scale.isFinite, c.scale > 0 else {
        throw ParityError("\(c.id): fontSize, maxWidth, and scale must be positive and finite")
    }

    let ct = try normalizeSide(c.coreText, for: c.text, caseId: c.id)
    let gp = try normalizeSide(c.gpui, for: c.text, caseId: c.id)

    var issues: [String] = []
    var lines: [String] = []

    if ct.scalarBoundaries != gp.scalarBoundaries {
        issues.append("cluster boundary mismatch (scalar indices): CoreText=\(ct.scalarBoundaries) GPUI=\(gp.scalarBoundaries)")
    }

    let baselineDiff = abs(ct.baseline - gp.baseline)
    if baselineDiff > tolerances.baseline {
        issues.append(String(format: "baseline diff %.4f > %.4f (CT=%.4f GPUI=%.4f)", baselineDiff, tolerances.baseline, ct.baseline, gp.baseline))
    }

    let widthDiff = abs(ct.width - gp.width)
    if widthDiff > tolerances.width {
        issues.append(String(format: "width diff %.4f > %.4f (CT=%.4f GPUI=%.4f)", widthDiff, tolerances.width, ct.width, gp.width))
    }

    var maxAdvDiff = 0.0
    if ct.advances.count == gp.advances.count {
        for i in 0..<ct.advances.count {
            let d = abs(ct.advances[i] - gp.advances[i])
            if d > maxAdvDiff { maxAdvDiff = d }
            if d > tolerances.advance {
                issues.append(String(format: "advance[%d] diff %.4f > %.4f (CT=%.4f GPUI=%.4f)", i, d, tolerances.advance, ct.advances[i], gp.advances[i]))
            }
        }
    } else {
        issues.append("advance count mismatch: CT=\(ct.advances.count) GPUI=\(gp.advances.count)")
    }

    var maxCaretDiff = 0.0
    if ct.caretOffsets.count == gp.caretOffsets.count {
        for i in 0..<ct.caretOffsets.count {
            let d = abs(ct.caretOffsets[i] - gp.caretOffsets[i])
            if d > maxCaretDiff { maxCaretDiff = d }
            if d > tolerances.caret {
                issues.append(String(format: "caret[%d] diff %.4f > %.4f (CT=%.4f GPUI=%.4f)", i, d, tolerances.caret, ct.caretOffsets[i], gp.caretOffsets[i]))
            }
        }
    } else {
        issues.append("caret count mismatch: CT=\(ct.caretOffsets.count) GPUI=\(gp.caretOffsets.count)")
    }

    let ctFallback = ct.fallbackFonts.isEmpty ? "none" : ct.fallbackFonts.joined(separator: ", ")
    let gpFallback = gp.fallbackFonts.isEmpty ? "none" : gp.fallbackFonts.joined(separator: ", ")
    let status = issues.isEmpty ? "PASS" : "FAIL"
    lines.append("\(status) \(c.category) (\(c.id))")
    lines.append(String(
        format: "  font=%@ %.1fpt locale=%@ scale=%.1fx | Δbaseline=%.4f (≤%.4f) Δwidth=%.4f (≤%.4f) maxΔadv=%.4f (≤%.4f) maxΔcaret=%.4f (≤%.4f)",
        c.font, c.fontSize, c.locale, c.scale,
        baselineDiff, tolerances.baseline,
        widthDiff, tolerances.width,
        maxAdvDiff, tolerances.advance,
        maxCaretDiff, tolerances.caret
    ))
    lines.append("  fallback: CoreText=[\(ctFallback)] GPUI=[\(gpFallback)] | clusters=\(ct.advances.count) sources=(\(ct.source), \(gp.source))")
    for issue in issues {
        lines.append("  - \(issue)")
    }

    return CaseComparison(id: c.id, category: c.category, passed: issues.isEmpty, lines: lines)
}

private func evaluateFixtures(_ fixtures: FixtureFile) -> (exitCode: Int32, report: String) {
    var reportLines: [String] = []
    var seenCategories = Set<String>()
    var failures = 0

    if fixtures.cases.isEmpty {
        return (1, "ERROR: fixture file contains no cases\nFixture lint: \(requiredCategories.count) missing paired shaping cases.")
    }

    for c in fixtures.cases {
        if !seenCategories.insert(c.category).inserted && requiredCategories.contains(c.category) {
            reportLines.append("FAIL duplicate required category '\(c.category)' in case '\(c.id)'")
            failures += 1
        }
        do {
            let cmp = try compareCase(c, tolerances: fixtures.tolerances)
            reportLines.append(contentsOf: cmp.lines)
            if !cmp.passed { failures += 1 }
        } catch {
            reportLines.append("FAIL \(c.category) (\(c.id)) - invalid fixture: \(error)")
            failures += 1
        }
    }

    let missing = requiredCategories.filter { !seenCategories.contains($0) }
    for cat in missing {
        reportLines.append("MISSING \(cat)")
        failures += 1
    }

    let covered = requiredCategories.count - missing.count
    reportLines.append("Fixture lint: \(covered)/\(requiredCategories.count) required categories present, \(missing.count) missing, \(failures) failing.")
    return (failures == 0 ? 0 : 1, reportLines.joined(separator: "\n"))
}

private func printCaptureInstructions() {
    print("""
    TextParity Capture Instructions
    ===============================

    Core Text (macOS):
      swift Devkit/TextParity/main.swift --capture-coretext
      Uses CoreText (CTLineCreateWithAttributedString, CTRunGetAdvances,
      CTLineGetOffsetForStringIndex) with offsetEncoding = "utf16" and records
      baseline, total width, cluster boundaries, advances, caret offsets, and
      per-run font + isFallback flags.

    GPUI (macOS / Linux):
      Shape the identical (text, font, fontSize, locale, maxWidth, scale) using
      GPUI's TextSystem.shape_line with offsetEncoding = "utf8" and emit:
        {
          "backend": "gpui",
          "source": "gpui-captured",
          "offsetEncoding": "utf8",
          "baseline": <ascent-relative baseline in pt>,
          "width": <line width in pt>,
          "boundaries": [<UTF-8 byte offsets from 0 to text.utf8.count>],
          "advances": [<advance per cluster interval in pt>],
          "caretOffsets": [<caret x offset per boundary in pt>],
          "segments": [
            { "start": <utf8>, "end": <utf8>, "font": "<name>", "isFallback": <bool>, "isRTL": <bool>, "glyphCount": <int> }
          ]
        }
    """)
}

#if canImport(CoreText)
private func captureCoreText() -> FixtureFile {
    let specs: [(id: String, category: String, text: String, font: String, fontSize: Double, locale: String, maxWidth: Double, scale: Double)] = [
        ("office_ligature", "latin_ligature", "Office fi fl", "Helvetica", 16, "en_US", 240, 2),
        ("decomposed_accents", "combining_marks", "cafe\u{0301} naive\u{0308}", "Helvetica", 16, "en_US", 240, 2),
        ("arabic_greeting", "rtl", "مرحبا بالعالم", "Helvetica", 16, "ar", 240, 2),
        ("zwj_family", "joined_emoji", "Hi \u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}!", "Helvetica", 16, "en_US", 240, 2),
    ]

    let tolerances = Tolerances(baseline: 0.5, width: 1.0, advance: 0.5, caret: 0.5)
    var cases: [ParityCase] = []

    for s in specs {
        let baseFont = CTFontCreateWithName(s.font as CFString, CGFloat(s.fontSize), nil)
        let baseName = CTFontCopyPostScriptName(baseFont) as String
        let attrs: [CFString: Any] = [
            kCTFontAttributeName: baseFont,
            kCTLanguageAttributeName: s.locale as CFString,
        ]
        let attrStr = CFAttributedStringCreate(nil, s.text as CFString, attrs as CFDictionary)!
        let line = CTLineCreateWithAttributedString(attrStr)

        var ascent: CGFloat = 0
        var descent: CGFloat = 0
        var leading: CGFloat = 0
        let width = CTLineGetTypographicBounds(line, &ascent, &descent, &leading)

        let nsText = s.text as NSString
        var boundaries: [Int] = [0]
        var cursor = 0
        while cursor < nsText.length {
            let r = nsText.rangeOfComposedCharacterSequence(at: cursor)
            cursor = r.location + r.length
            boundaries.append(cursor)
        }

        let carets: [Double] = boundaries.map { b in
            Double(CTLineGetOffsetForStringIndex(line, b, nil))
        }

        // For RTL, visual caret offsets decrease monotonically across logical order;
        // measure each cluster advance as |Δcaret| when visual ordering reverses.
        var advances: [Double] = []
        for i in 0..<(carets.count - 1) {
            advances.append(abs(carets[i + 1] - carets[i]))
        }

        let ctRuns = CTLineGetGlyphRuns(line) as! [CTRun]
        var segments: [RecordedRunSegment] = []
        for run in ctRuns {
            let range = CTRunGetStringRange(run)
            let runAttrs = CTRunGetAttributes(run) as NSDictionary
            let runFont = (runAttrs[kCTFontAttributeName as String] as! CTFont)
            let runName = CTFontCopyPostScriptName(runFont) as String
            let status = CTRunGetStatus(run)
            let isRTL = status.contains(.rightToLeft)
            let glyphCount = CTRunGetGlyphCount(run)
            segments.append(RecordedRunSegment(
                start: range.location,
                end: range.location + range.length,
                font: runName,
                isFallback: runName != baseName,
                isRTL: isRTL,
                glyphCount: glyphCount
            ))
        }

        let ctSide = RecordedSide(
            backend: "coreText",
            source: "coretext-macos-captured",
            offsetEncoding: .utf16,
            baseline: Double(ascent),
            width: width,
            boundaries: boundaries,
            advances: advances,
            caretOffsets: carets,
            segments: segments
        )

        // Paired UTF-8 projection helper for seeding GPUI fixtures.
        let utf16ToUtf8 = Dictionary(uniqueKeysWithValues: buildBoundaryMap(for: s.text, encoding: .utf16).map { ($0.key, $0.value) })
        let scalarToUtf8: [Int: Int] = {
            var m: [Int: Int] = [0: 0]
            var sc = 0
            var u8 = 0
            for scalar in s.text.unicodeScalars {
                sc += 1
                u8 += scalar.utf8.count
                m[sc] = u8
            }
            return m
        }()
        let gpuiBoundaries = boundaries.compactMap { utf16ToUtf8[$0].flatMap { scalarToUtf8[$0] } }
        let gpuiSegments = segments.map { seg -> RecordedRunSegment in
            let s0 = scalarToUtf8[utf16ToUtf8[seg.start]!]!
            let s1 = scalarToUtf8[utf16ToUtf8[seg.end]!]!
            return RecordedRunSegment(start: s0, end: s1, font: seg.font, isFallback: seg.isFallback, isRTL: seg.isRTL, glyphCount: seg.glyphCount)
        }
        let gpuiSide = RecordedSide(
            backend: "gpui",
            source: "gpui-paired-reference",
            offsetEncoding: .utf8,
            baseline: Double(ascent),
            width: width,
            boundaries: gpuiBoundaries,
            advances: advances,
            caretOffsets: carets,
            segments: gpuiSegments
        )

        cases.append(ParityCase(
            id: s.id,
            category: s.category,
            text: s.text,
            font: s.font,
            fontSize: s.fontSize,
            locale: s.locale,
            maxWidth: s.maxWidth,
            scale: s.scale,
            coreText: ctSide,
            gpui: gpuiSide
        ))
    }

    return FixtureFile(schemaVersion: 1, tolerances: tolerances, cases: cases)
}
#endif

private func runSelfTest(against fixtures: FixtureFile) -> Int32 {
    var failed = 0

    func expectFail(_ name: String, _ modified: FixtureFile, containing expected: String) {
        let res = evaluateFixtures(modified)
        if res.exitCode != 0, res.report.contains(expected) {
            print("SELFTEST PASS \(name) (rejected with nonzero exit)")
        } else {
            print("SELFTEST FAIL \(name) (exit=\(res.exitCode), expected '\(expected)')")
            failed += 1
        }
    }

    // 1. Deliberate one-cluster shift: shift a boundary to a different valid scalar offset (same count)
    var shiftedCases = fixtures.cases
    if let emojiIdx = shiftedCases.firstIndex(where: { $0.category == "joined_emoji" }) {
        let e = shiftedCases[emojiIdx]
        var b = e.gpui.boundaries
        for idx in 1..<(b.count - 1) {
            let textUtf8 = Array(e.text.utf8)
            var next = b[idx - 1] + 1
            while next < b[idx], (textUtf8[next] & 0xC0) == 0x80 { next += 1 }
            if next < b[idx] {
                b[idx] = next
                break
            }
        }
        let badGpui = RecordedSide(
            backend: e.gpui.backend,
            source: e.gpui.source,
            offsetEncoding: e.gpui.offsetEncoding,
            baseline: e.gpui.baseline,
            width: e.gpui.width,
            boundaries: b,
            advances: e.gpui.advances,
            caretOffsets: e.gpui.caretOffsets,
            segments: e.gpui.segments
        )
        shiftedCases[emojiIdx] = ParityCase(
            id: e.id, category: e.category, text: e.text, font: e.font,
            fontSize: e.fontSize, locale: e.locale, maxWidth: e.maxWidth,
            scale: e.scale, coreText: e.coreText, gpui: badGpui
        )
    }
    expectFail("one_cluster_shift", FixtureFile(schemaVersion: fixtures.schemaVersion, tolerances: fixtures.tolerances, cases: shiftedCases), containing: "cluster boundary mismatch")

    // 2. Empty runs rejection
    var emptyCases = fixtures.cases
    if let first = emptyCases.first {
        let emptyGpui = RecordedSide(
            backend: first.gpui.backend, source: first.gpui.source,
            offsetEncoding: first.gpui.offsetEncoding, baseline: first.gpui.baseline,
            width: first.gpui.width, boundaries: first.gpui.boundaries,
            advances: first.gpui.advances, caretOffsets: first.gpui.caretOffsets,
            segments: []
        )
        emptyCases[0] = ParityCase(
            id: first.id, category: first.category, text: first.text, font: first.font,
            fontSize: first.fontSize, locale: first.locale, maxWidth: first.maxWidth,
            scale: first.scale, coreText: first.coreText, gpui: emptyGpui
        )
    }
    expectFail("empty_runs", FixtureFile(schemaVersion: fixtures.schemaVersion, tolerances: fixtures.tolerances, cases: emptyCases), containing: "segments must not be empty")

    // 3. Invalid UTF-16 surrogate-half boundary offset rejection
    if let emojiIdx = fixtures.cases.firstIndex(where: { $0.category == "joined_emoji" }) {
        var invalidOffsetCases = fixtures.cases
        let e = invalidOffsetCases[emojiIdx]
        var badB = e.coreText.boundaries
        if badB.count >= 3 {
            // Index inside the first surrogate pair of the ZWJ emoji sequence.
            for idx in 1..<(badB.count - 1) where badB[idx] - badB[idx - 1] >= 2 {
                badB[idx] = badB[idx - 1] + 1
                break
            }
        }
        let badCt = RecordedSide(
            backend: e.coreText.backend, source: e.coreText.source,
            offsetEncoding: e.coreText.offsetEncoding, baseline: e.coreText.baseline,
            width: e.coreText.width, boundaries: badB,
            advances: e.coreText.advances, caretOffsets: e.coreText.caretOffsets,
            segments: e.coreText.segments
        )
        invalidOffsetCases[emojiIdx] = ParityCase(
            id: e.id, category: e.category, text: e.text, font: e.font,
            fontSize: e.fontSize, locale: e.locale, maxWidth: e.maxWidth,
            scale: e.scale, coreText: badCt, gpui: e.gpui
        )
        expectFail("invalid_utf16_boundary", FixtureFile(schemaVersion: fixtures.schemaVersion, tolerances: fixtures.tolerances, cases: invalidOffsetCases), containing: "scalar boundary")
    } else {
        print("SELFTEST FAIL invalid_utf16_boundary (no joined_emoji case)")
        failed += 1
    }

    // 4. Missing required category rejection
    let droppedCases = Array(fixtures.cases.dropLast())
    expectFail("missing_category", FixtureFile(schemaVersion: fixtures.schemaVersion, tolerances: fixtures.tolerances, cases: droppedCases), containing: "MISSING ")

    print("Self-test: \(4 - failed)/4 negative checks passed.")
    return failed == 0 ? 0 : 1
}

let args = Array(CommandLine.arguments.dropFirst())
if args.first == "--capture-instructions" {
    printCaptureInstructions()
    exit(0)
}
if args.first == "--capture-coretext" {
    #if canImport(CoreText)
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
    let data = try encoder.encode(captureCoreText())
    print(String(data: data, encoding: .utf8)!)
    exit(0)
    #else
    fputs("CoreText capture is only available on macOS.\n", stderr)
    exit(2)
    #endif
}

let selftest = args.contains("--selftest")
let paths = args.filter { !$0.hasPrefix("--") }
guard let fixturePath = paths.first else {
    fputs("Usage: swift Devkit/TextParity/main.swift <fixtures.json> [--selftest] | --capture-coretext | --capture-instructions\n", stderr)
    exit(2)
}

let url = URL(fileURLWithPath: fixturePath)
let data = try Data(contentsOf: url)
private let fixtures = try JSONDecoder().decode(FixtureFile.self, from: data)

if selftest {
    let result = evaluateFixtures(fixtures)
    print(result.report)
    if result.exitCode != 0 { exit(result.exitCode) }
    exit(runSelfTest(against: fixtures))
}

let result = evaluateFixtures(fixtures)
print(result.report)
exit(result.exitCode)
