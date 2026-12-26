import Foundation

package enum LoomRegex {
    static let patternLimit = 128
    static let inputLimit = 4_096
    static let workLimit = 65_536
    static let maxGroups = 8
    static let maxMatches = 64

    struct AsciiMask {
        var lo: UInt64
        var hi: UInt64
        static let empty = AsciiMask(lo: 0, hi: 0)
        static let full = AsciiMask(lo: ~0, hi: ~0)

        @inline(__always) mutating func insert(_ byte: Int) {
            if byte < 64 { lo |= 1 &<< UInt64(byte) }
            else if byte < 128 { hi |= 1 &<< UInt64(byte - 64) }
        }
        @inline(__always) func contains(_ byte: UInt8) -> Bool {
            byte < 64 ? (lo & (1 &<< UInt64(byte))) != 0 : (hi & (1 &<< UInt64(byte - 64))) != 0
        }
        @inline(__always) func union(_ other: AsciiMask) -> AsciiMask { AsciiMask(lo: lo | other.lo, hi: hi | other.hi) }
        @inline(__always) func intersects(_ other: AsciiMask) -> Bool { (lo & other.lo) != 0 || (hi & other.hi) != 0 }
        var isEmpty: Bool { lo == 0 && hi == 0 }
        var isFull: Bool { lo == ~0 && hi == ~0 }
        var count: Int { lo.nonzeroBitCount + hi.nonzeroBitCount }
        var inverted: AsciiMask { AsciiMask(lo: ~lo, hi: ~hi) }

        var singleByte: UInt8? {
            if lo != 0 && hi == 0 && (lo & (lo &- 1)) == 0 { return UInt8(lo.trailingZeroBitCount) }
            if lo == 0 && hi != 0 && (hi & (hi &- 1)) == 0 { return UInt8(hi.trailingZeroBitCount + 64) }
            return nil
        }

        var contiguousRange: (UInt8, UInt8)? {
            if isEmpty { return nil }
            let word: UInt64
            let base: Int
            if hi == 0 { word = lo; base = 0 }
            else if lo == 0 { word = hi; base = 64 }
            else { return nil }
            let first = word.trailingZeroBitCount
            let shifted = word >> first
            guard (shifted & (shifted &+ 1)) == 0 else { return nil }
            let len = (~shifted).trailingZeroBitCount
            return (UInt8(base + first), UInt8(base + first + len - 1))
        }

        static let digit = AsciiMask(lo: 0x03FF_0000_0000_0000, hi: 0)
        static let space = AsciiMask(lo: 0x0000_0001_0000_3E00, hi: 0)
        static let word = AsciiMask(lo: 0x03FF_0000_0000_0000, hi: 0x07FF_FFFE_87FF_FFFE)
        static let anyExceptNewline = AsciiMask(lo: ~((1 &<< 10) | (1 &<< 13)), hi: ~0)
    }

    @inline(__always)
    static func isAllAscii(_ utf8: String.UTF8View) -> Bool {
        for b in utf8 {
            if b >= 128 { return false }
        }
        return true
    }

    @inline(__always)
    static func containsByteRange(_ utf8: String.UTF8View, lo: UInt8, hi: UInt8) -> Bool {
        for b in utf8 {
            if b >= lo && b <= hi { return true }
        }
        return false
    }

    @inline(__always)
    static func containsAsciiMask(_ utf8: String.UTF8View, mask: AsciiMask) -> Bool {
        for b in utf8 {
            if b < 128 && mask.contains(b) { return true }
        }
        return false
    }

    @inline(__always)
    static func containsBytes(_ utf8: String.UTF8View, from start: String.Index, prefix: [UInt8]) -> String.Index? {
        let p0 = prefix[0]
        let plen = prefix.count
        let end = utf8.endIndex
        var idx = start
        while idx < end {
            guard let found = utf8[idx...].firstIndex(of: p0) else { return nil }
            if plen == 1 { return found }
            var u = utf8.index(after: found)
            var ok = true
            var j = 1
            while j < plen {
                if u == end || utf8[u] != prefix[j] {
                    ok = false
                    break
                }
                u = utf8.index(after: u)
                j += 1
            }
            if ok { return found }
            idx = utf8.index(after: found)
        }
        return nil
    }

    enum Predicate {
        case scalar(UInt32)
        case anyExceptNewline
        case digit(inverted: Bool)
        case word(inverted: Bool)
        case space(inverted: Bool)
        case range(UInt32, UInt32, inverted: Bool)
        case ranges([ClosedRange<UInt32>], inverted: Bool)
        case categories(Categories, [ClosedRange<UInt32>], inverted: Bool)

        func asciiMask() -> AsciiMask {
            func fill(_ ranges: [ClosedRange<UInt32>], into m: inout AsciiMask) {
                for r in ranges where r.lowerBound < 128 {
                    let hi = min(Int(r.upperBound), 127)
                    if Int(r.lowerBound) <= hi {
                        for b in Int(r.lowerBound)...hi { m.insert(b) }
                    }
                }
            }
            switch self {
            case let .scalar(value):
                var m = AsciiMask.empty
                if value < 128 { m.insert(Int(value)) }
                return m
            case .anyExceptNewline: return .anyExceptNewline
            case let .digit(inv): return inv ? AsciiMask.digit.inverted : .digit
            case let .word(inv): return inv ? AsciiMask.word.inverted : .word
            case let .space(inv): return inv ? AsciiMask.space.inverted : .space
            case let .range(lo, hi, inv):
                var m = AsciiMask.empty
                fill([lo...hi], into: &m)
                return inv ? m.inverted : m
            case let .ranges(ranges, inv):
                var m = AsciiMask.empty
                fill(ranges, into: &m)
                return inv ? m.inverted : m
            case let .categories(cats, ranges, inv):
                var m = AsciiMask.empty
                if cats.contains(.letter) { m.hi |= 0x07FF_FFFE_07FF_FFFE }
                if cats.contains(.number) { m.lo |= 0x03FF_0000_0000_0000 }
                fill(ranges, into: &m)
                return inv ? m.inverted : m
            }
        }

        var canAcceptNonAscii: Bool {
            switch self {
            case let .scalar(value): return value >= 128
            case .anyExceptNewline: return true
            case let .digit(inverted): return inverted
            case let .word(inverted): return inverted
            case let .space(inverted): return inverted
            case let .range(_, upper, inverted): return inverted || upper >= 128
            case let .ranges(ranges, inverted): return inverted || ranges.contains { $0.upperBound >= 128 }
            case .categories: return true
            }
        }

        @inline(__always)
        func accepts(_ scalar: UInt32) -> Bool {
            switch self {
            case let .scalar(value):
                return scalar == value
            case .anyExceptNewline:
                return scalar != 10 && scalar != 13
            case let .digit(inverted):
                return (scalar >= 48 && scalar <= 57) != inverted
            case let .word(inverted):
                let isWord = (scalar >= 48 && scalar <= 57) || (scalar >= 65 && scalar <= 90) || scalar == 95 || (scalar >= 97 && scalar <= 122)
                return isWord != inverted
            case let .space(inverted):
                let isSpace = scalar == 32 || (scalar >= 9 && scalar <= 13)
                return isSpace != inverted
            case let .range(lower, upper, inverted):
                return (scalar >= lower && scalar <= upper) != inverted
            case let .ranges(ranges, inverted):
                for range in ranges where range.contains(scalar) { return !inverted }
                return inverted
            case let .categories(categories, ranges, inverted):
                if categories.contains(scalar) { return !inverted }
                for range in ranges where range.contains(scalar) { return !inverted }
                return inverted
            }
        }
    }

    struct Categories: OptionSet {
        let rawValue: UInt8
        static let letter = Categories(rawValue: 1)
        static let mark = Categories(rawValue: 2)
        static let number = Categories(rawValue: 4)

        func contains(_ scalar: UInt32) -> Bool {
            if scalar < 128 {
                let folded = scalar | 0x20
                return (contains(.letter) && folded >= 97 && folded <= 122) || (contains(.number) && scalar >= 48 && scalar <= 57)
            }
            if contains(.letter), (scalar >= 0x0410 && scalar <= 0x044F) || scalar == 0x0401 || scalar == 0x0451 {
                return true
            }
            guard let category = Unicode.Scalar(scalar)?.properties.generalCategory else { return false }
            switch category {
            case .uppercaseLetter, .lowercaseLetter, .titlecaseLetter, .modifierLetter, .otherLetter: return contains(.letter)
            case .nonspacingMark, .spacingMark, .enclosingMark: return contains(.mark)
            case .decimalNumber, .letterNumber, .otherNumber: return contains(.number)
            default: return false
            }
        }
    }

    enum Assertion {
        case start, end, boundary, interior

        func accepts(left: UInt32?, right: UInt32?) -> Bool {
            switch self {
            case .start: return left == nil
            case .end: return right == nil
            case .boundary, .interior:
                let word = Predicate.word(inverted: false)
                let changes = (left.map(word.accepts) ?? false) != (right.map(word.accepts) ?? false)
                return changes == (self == .boundary)
            }
        }
    }

    indirect enum PatternNode {
        case character(Predicate)
        case assertion(Assertion)
        case sequence([PatternNode])
        case alternatives([PatternNode])
        case repeatNode(PatternNode, Repetition)
        case group(Int, PatternNode)
        case counted(PatternNode, minimum: Int, maximum: Int?)
    }

    enum Repetition {
        case optional, zeroOrMore, oneOrMore
    }

    enum Instruction {
        case accept
        case character(Predicate, Int)
        case split(Int, Int)
        case loop(Int, Int)
        case enterLoop(Int, Int)
        case assertion(Assertion, Int)
        case save(Int, Int)
    }

    private typealias CaptureSlots = SIMD4<Int16>

    private struct Thread {
        var pc: Int
        var slots: CaptureSlots = .init(repeating: -1)
    }

    private struct SearchScratch {
        var current: [Thread] = []
        var next: [Thread] = []
        var stack: [Thread] = []
        var visited: [Int]
        var generation = 0
        let groupStartSlot: Int

        init(programCount: Int, group: Int) {
            visited = [Int](repeating: -1, count: programCount)
            groupStartSlot = group * 2
            let capacity = min(programCount, 32)
            current.reserveCapacity(capacity)
            next.reserveCapacity(capacity)
            stack.reserveCapacity(capacity)
        }
    }

    package static func matches(_ input: String, pattern: String, cache: ProgramCache? = nil) -> Bool? {
        guard let program = program(for: pattern, input: input, captures: false, cache: cache) else { return nil }
        return matches(input, program: program)
    }

    struct Atom {
        let predicate: Predicate
        let mask: AsciiMask
        let literalByte: UInt8?
        let min: Int
        let max: Int?
        let canAcceptNonAscii: Bool

        init(_ predicate: Predicate, min: Int, max: Int?) {
            self.predicate = predicate
            self.min = min
            self.max = max
            mask = predicate.asciiMask()
            canAcceptNonAscii = predicate.canAcceptNonAscii
            if case let .scalar(value) = predicate, value < 128 { literalByte = UInt8(value) } else { literalByte = nil }
        }

        @inline(__always)
        func acceptsByte(_ b: UInt8) -> Bool {
            if let lit = literalByte { return b == lit }
            return mask.contains(b)
        }

        @inline(__always)
        func advance(_ position: inout String.Index, in utf8: String.UTF8View, scalars: String.UnicodeScalarView?) -> Bool {
            let byte = utf8[position]
            if byte < 128 {
                guard acceptsByte(byte) else { return false }
                position = utf8.index(after: position)
            } else {
                guard let scalars, canAcceptNonAscii, predicate.accepts(scalars[position].value) else { return false }
                position = scalars.index(after: position)
            }
            return true
        }
    }

    struct AtomGroup {
        let group: Int
        let startAtom: Int
        let endAtom: Int
    }

    final class AtomSeqPlan {
        let atoms: [Atom]
        let groups: [AtomGroup]
        let anchoredStart: Bool
        let anchoredEnd: Bool
        let literalPrefix: [UInt8]
        let anchorAtom: Int
        let anchorByte: UInt8?
        let allAsciiOnly: Bool

        init(atoms: [Atom], groups: [AtomGroup], anchoredStart: Bool, anchoredEnd: Bool, literalPrefix: [UInt8], anchorAtom: Int, anchorByte: UInt8?, allAsciiOnly: Bool) {
            self.atoms = atoms
            self.groups = groups
            self.anchoredStart = anchoredStart
            self.anchoredEnd = anchoredEnd
            self.literalPrefix = literalPrefix
            self.anchorAtom = anchorAtom
            self.anchorByte = anchorByte
            self.allAsciiOnly = allAsciiOnly
        }

        func groupRange(for group: Int) -> (Int, Int)? {
            if group == 0 { return (0, atoms.count) }
            for g in groups where g.group == group { return (g.startAtom, g.endAtom) }
            return nil
        }

        enum MatchResult {
            case matched(String.Index, String.Index, String.Index, String.Index)
            case noMatch
            case fallback
        }

        func matches(_ input: String) -> Bool? {
            let utf8 = input.utf8
            if anchoredStart && allAsciiOnly {
                let endIdx = utf8.endIndex
                var pos = utf8.startIndex
                for a in atoms {
                    if a.min == 1 && a.max == 1 {
                        if pos >= endIdx { return false }
                        let b = utf8[pos]
                        if b >= 128 || !a.acceptsByte(b) { return false }
                        pos = utf8.index(after: pos)
                        continue
                    }
                    var c = 0
                    let mx = a.max ?? Int.max
                    while c < mx && pos < endIdx {
                        let b = utf8[pos]
                        if b >= 128 || !a.acceptsByte(b) { break }
                        pos = utf8.index(after: pos)
                        c += 1
                    }
                    if c < a.min { return false }
                }
                return !anchoredEnd || pos == endIdx
            }
            if anchoredStart {
                let scalars = input.unicodeScalars
                var dummyS = utf8.startIndex
                var dummyE = utf8.startIndex
                var budget = max(workLimit, utf8.count * 8)
                return matchFrom(utf8, scalars: scalars, start: utf8.startIndex, atomIdx: 0, targetStart: -1, targetEnd: -1, gStart: &dummyS, gEnd: &dummyE, budget: &budget) != nil
            }
            let scalars = allAsciiOnly ? nil : input.unicodeScalars
            var budget = max(workLimit, utf8.count * 8)
            switch findMatch(utf8, scalars: scalars, from: utf8.startIndex, group: 0, budget: &budget) {
            case .matched: return true
            case .noMatch: return false
            case .fallback: return nil
            }
        }

        func findMatch(
            _ utf8: String.UTF8View,
            scalars: String.UnicodeScalarView?,
            from origin: String.Index,
            group: Int,
            budget: inout Int
        ) -> MatchResult {
            let endIdx = utf8.endIndex
            let tRange = groupRange(for: group)
            let tStart = tRange?.0 ?? -1
            let tEnd = tRange?.1 ?? -1
            var gs = origin
            var ge = origin

            if anchoredStart {
                if origin != utf8.startIndex { return .noMatch }
                guard let mEnd = matchFrom(utf8, scalars: scalars, start: origin, atomIdx: 0, targetStart: tStart, targetEnd: tEnd, gStart: &gs, gEnd: &ge, budget: &budget) else {
                    return .noMatch
                }
                return .matched(origin, mEnd, group == 0 ? origin : gs, group == 0 ? mEnd : ge)
            }

            if anchorAtom == 1, let ab = anchorByte {
                let a0 = atoms[0]
                let a0Min = a0.min
                let a0Max = a0.max
                var scan = origin
                while scan < endIdx {
                    if budget <= 0 { return .fallback }
                    guard let at = utf8[scan...].firstIndex(of: ab) else { return .noMatch }
                    var left = at
                    var leftCount = 0
                    while left > origin {
                        if let mx = a0Max, leftCount >= mx { break }
                        budget -= 1
                        if budget <= 0 { return .fallback }
                        let pbIdx = utf8.index(before: left)
                        let pb = utf8[pbIdx]
                        if pb < 128 {
                            if !a0.acceptsByte(pb) { break }
                            left = pbIdx
                            leftCount += 1
                        } else if let sc = scalars, a0.canAcceptNonAscii {
                            let prev = sc.index(before: left)
                            if !a0.predicate.accepts(sc[prev].value) { break }
                            left = prev
                            leftCount += 1
                        } else {
                            break
                        }
                    }
                    if leftCount >= a0Min {
                        let afterAnchor = utf8.index(after: at)
                        var rgs = afterAnchor
                        var rge = afterAnchor
                        let mEndOpt: String.Index?
                        if atoms.count == 2 {
                            mEndOpt = (!anchoredEnd || afterAnchor == endIdx) ? afterAnchor : nil
                        } else {
                            mEndOpt = matchFrom(utf8, scalars: scalars, start: afterAnchor, atomIdx: 2, targetStart: tStart, targetEnd: tEnd, gStart: &rgs, gEnd: &rge, budget: &budget)
                            if budget <= 0 { return .fallback }
                        }
                        if let mEnd = mEndOpt {
                            let outS: String.Index
                            let outE: String.Index
                            if group == 0 {
                                outS = left
                                outE = mEnd
                            } else {
                                if tStart == 0 { outS = left }
                                else if tStart == 1 { outS = at }
                                else if tStart == 2 { outS = afterAnchor }
                                else { outS = rgs }
                                if tEnd == 1 { outE = at }
                                else if tEnd == 2 { outE = afterAnchor }
                                else { outE = rge }
                            }
                            return .matched(left, mEnd, outS, outE)
                        }
                    }
                    scan = utf8.index(after: at)
                }
                return .noMatch
            }

            let prefix = literalPrefix
            if !prefix.isEmpty {
                var scan = origin
                while scan < endIdx {
                    if budget <= 0 { return .fallback }
                    guard let start = containsBytes(utf8, from: scan, prefix: prefix) else { return .noMatch }
                    if let mEnd = matchFrom(utf8, scalars: scalars, start: start, atomIdx: 0, targetStart: tStart, targetEnd: tEnd, gStart: &gs, gEnd: &ge, budget: &budget) {
                        return .matched(start, mEnd, group == 0 ? start : gs, group == 0 ? mEnd : ge)
                    }
                    if budget <= 0 { return .fallback }
                    scan = utf8.index(after: start)
                }
                return .noMatch
            }

            let a0 = atoms[0]
            let canSkipRun = a0.min >= 1 && a0.max == nil
            var scan = origin
            while scan < endIdx {
                if budget <= 0 { return .fallback }
                let b = utf8[scan]
                let canStart: Bool
                let nextScan: String.Index
                if b < 128 {
                    canStart = a0.min == 0 || a0.acceptsByte(b)
                    nextScan = utf8.index(after: scan)
                } else if let sc = scalars {
                    canStart = a0.min == 0 || (a0.canAcceptNonAscii && a0.predicate.accepts(sc[scan].value))
                    nextScan = sc.index(after: scan)
                } else {
                    canStart = a0.min == 0
                    var after = utf8.index(after: scan)
                    while after < endIdx && (utf8[after] & 0xC0) == 0x80 {
                        after = utf8.index(after: after)
                    }
                    nextScan = after
                }
                if canStart {
                    if let mEnd = matchFrom(utf8, scalars: scalars, start: scan, atomIdx: 0, targetStart: tStart, targetEnd: tEnd, gStart: &gs, gEnd: &ge, budget: &budget) {
                        return .matched(scan, mEnd, group == 0 ? scan : gs, group == 0 ? mEnd : ge)
                    }
                    if budget <= 0 { return .fallback }
                    if canSkipRun {
                        var runEnd = nextScan
                        while runEnd < endIdx {
                            if !a0.advance(&runEnd, in: utf8, scalars: scalars) { break }
                        }
                        scan = runEnd > scan ? runEnd : nextScan
                        continue
                    }
                }
                scan = nextScan
            }
            return .noMatch
        }

        private func matchFrom(
            _ utf8: String.UTF8View,
            scalars: String.UnicodeScalarView?,
            start: String.Index,
            atomIdx: Int,
            targetStart: Int,
            targetEnd: Int,
            gStart: inout String.Index,
            gEnd: inout String.Index,
            budget: inout Int
        ) -> String.Index? {
            let endIdx = utf8.endIndex
            let atomCount = atoms.count
            var i = atomIdx
            var pos = start
            while i < atomCount {
                budget -= 1
                if budget <= 0 { return nil }
                let a = atoms[i]
                if i == targetStart { gStart = pos }
                let minC = a.min
                let maxC = a.max
                if minC == 1 && maxC == 1 {
                    guard pos < endIdx, a.advance(&pos, in: utf8, scalars: scalars) else { return nil }
                } else {
                    let limit = maxC ?? Int.max
                    var count = 0
                    while count < limit && pos < endIdx {
                        budget -= 1
                        if budget <= 0 { return nil }
                        if !a.advance(&pos, in: utf8, scalars: scalars) { break }
                        count += 1
                    }
                    if count < minC { return nil }
                }
                i += 1
                if i == targetEnd { gEnd = pos }
            }
            if anchoredEnd && pos != endIdx { return nil }
            return pos
        }
    }

    final class LiteralAltsPlan {
        let prefixBoundary: Bool
        let suffixBoundary: Bool
        let anchoredStart: Bool
        let anchoredEnd: Bool
        let alts: [[UInt8]]
        let firstMask: AsciiMask

        init(prefixBoundary: Bool, suffixBoundary: Bool, anchoredStart: Bool, anchoredEnd: Bool, alts: [[UInt8]], firstMask: AsciiMask) {
            self.prefixBoundary = prefixBoundary
            self.suffixBoundary = suffixBoundary
            self.anchoredStart = anchoredStart
            self.anchoredEnd = anchoredEnd
            self.alts = alts
            self.firstMask = firstMask
        }

        func matches(_ utf8: String.UTF8View) -> Bool {
            let endIdx = utf8.endIndex
            let wordMask = AsciiMask.word
            let startIdx = utf8.startIndex
            var pos = startIdx
            var prevIsWord = false
            while pos < endIdx {
                if anchoredStart && pos != startIdx { return false }
                let b = utf8[pos]
                if b < 128 && firstMask.contains(b) {
                    let curIsWord = wordMask.contains(b)
                    if !prefixBoundary || prevIsWord != curIsWord {
                        for alt in alts where alt[0] == b {
                            var u = utf8.index(after: pos)
                            var ok = true
                            var j = 1
                            let alen = alt.count
                            while j < alen {
                                if u == endIdx || utf8[u] != alt[j] {
                                    ok = false
                                    break
                                }
                                u = utf8.index(after: u)
                                j += 1
                            }
                            if ok {
                                if anchoredEnd && u != endIdx { continue }
                                if suffixBoundary {
                                    let lastIsWord = wordMask.contains(alt[alen - 1])
                                    let nextIsWord = u < endIdx && utf8[u] < 128 && wordMask.contains(utf8[u])
                                    if lastIsWord == nextIsWord { continue }
                                }
                                return true
                            }
                        }
                    }
                    prevIsWord = curIsWord
                } else {
                    prevIsWord = b < 128 && wordMask.contains(b)
                }
                pos = utf8.index(after: pos)
            }
            return false
        }
    }


    struct BitsetNFA64 {
        struct AssertionEntry {
            let bit: UInt64
            let kind: UInt8
            let contClosure: UInt64
        }

        struct NonAsciiCharEntry {
            let bit: UInt64
            let predicate: Predicate
            let contClosure: UInt64
        }

        let startClosure: UInt64
        let contClosure: [UInt64]
        let byteAccept: [UInt64]
        let nonAsciiChars: [NonAsciiCharEntry]
        let assertionMask: UInt64
        let assertions: [AssertionEntry]
        let hasWordAssertions: Bool
        let startMask: AsciiMask
        let singleStart: UInt8?
        let anchoredStart: Bool
        let canAcceptEmpty: Bool

        init?(
            instructions: [Instruction],
            start: Int,
            predMasks: [AsciiMask],
            startMask: AsciiMask,
            anchoredStart: Bool,
            canAcceptEmpty: Bool
        ) {
            let n = instructions.count
            var compactBit = [Int](repeating: -1, count: n)
            compactBit[0] = 0
            var activeCount = 1
            for pc in 1..<n {
                switch instructions[pc] {
                case .character, .assertion:
                    if activeCount >= 64 { return nil }
                    compactBit[pc] = activeCount
                    activeCount += 1
                default:
                    break
                }
            }

            var closures = [UInt64](repeating: 0, count: n)
            var visited = [Int](repeating: -1, count: n)
            var stack: [Int] = []
            stack.reserveCapacity(n)
            for root in 0..<n {
                var mask: UInt64 = 0
                stack.removeAll(keepingCapacity: true)
                stack.append(root)
                while let pc = stack.popLast() {
                    if visited[pc] == root { continue }
                    visited[pc] = root
                    switch instructions[pc] {
                    case .accept:
                        mask |= 1
                    case .character, .assertion:
                        let cb = compactBit[pc]
                        if cb >= 0 { mask |= 1 &<< UInt64(cb) }
                    case let .split(first, second), let .loop(first, second):
                        stack.append(first)
                        stack.append(second)
                    case let .enterLoop(branch, _):
                        stack.append(branch)
                    case let .save(_, continuation):
                        stack.append(continuation)
                    }
                }
                closures[root] = mask
            }

            var cont = [UInt64](repeating: 0, count: activeCount)
            var bytes = [UInt64](repeating: 0, count: 128)
            var nonAscii: [NonAsciiCharEntry] = []
            var aMask: UInt64 = 0
            var aEntries: [AssertionEntry] = []
            var wordAssert = false

            for pc in 1..<n {
                let cb = compactBit[pc]
                if cb < 0 { continue }
                let bit: UInt64 = 1 &<< UInt64(cb)
                switch instructions[pc] {
                case let .character(predicate, continuation):
                    let cc = closures[continuation]
                    cont[cb] = cc
                    let pm = predMasks[pc]
                    var lo = pm.lo
                    while lo != 0 {
                        let b = lo.trailingZeroBitCount
                        lo &= lo &- 1
                        bytes[b] |= bit
                    }
                    var hi = pm.hi
                    while hi != 0 {
                        let b = hi.trailingZeroBitCount
                        hi &= hi &- 1
                        bytes[b + 64] |= bit
                    }
                    if predicate.canAcceptNonAscii {
                        nonAscii.append(NonAsciiCharEntry(bit: bit, predicate: predicate, contClosure: cc))
                    }
                case let .assertion(test, continuation):
                    aMask |= bit
                    let kind: UInt8
                    switch test {
                    case .start: kind = 0
                    case .end: kind = 1
                    case .boundary:
                        kind = 2
                        wordAssert = true
                    case .interior:
                        kind = 3
                        wordAssert = true
                    }
                    aEntries.append(AssertionEntry(bit: bit, kind: kind, contClosure: closures[continuation]))
                default:
                    break
                }
            }

            startClosure = closures[start]
            contClosure = cont
            byteAccept = bytes
            nonAsciiChars = nonAscii
            assertionMask = aMask
            assertions = aEntries
            hasWordAssertions = wordAssert
            self.startMask = startMask
            self.singleStart = startMask.singleByte
            self.anchoredStart = anchoredStart
            self.canAcceptEmpty = canAcceptEmpty
        }

        @inline(__always)
        func resolveAssertions(_ states: UInt64, atStart: Bool, atEnd: Bool, isBoundary: Bool) -> UInt64 {
            var current = states
            let aMask = assertionMask
            var seen: UInt64 = 0
            while true {
                let pending = current & aMask & ~seen
                if pending == 0 { return current }
                seen |= pending
                for a in assertions where (pending & a.bit) != 0 {
                    let ok: Bool
                    switch a.kind {
                    case 0: ok = atStart
                    case 1: ok = atEnd
                    case 2: ok = isBoundary
                    default: ok = !isBoundary
                    }
                    if ok { current |= a.contClosure }
                }
            }
        }

        func matchesAscii(_ utf8: String.UTF8View) -> Bool {
            var active: UInt64 = 0
            var prevIsWord = false
            var atStart = true
            let byteAccept = self.byteAccept
            let contClosure = self.contClosure
            let startClosure = self.startClosure
            let startMask = self.startMask
            let wordMask = AsciiMask.word
            let anchored = self.anchoredStart
            let hasAssertions = !assertions.isEmpty
            let useWord = self.hasWordAssertions
            let canPrefilter = !anchored && !canAcceptEmpty && !startMask.isFull
            let single = canPrefilter ? self.singleStart : nil
            let aMask = self.assertionMask

            for b in utf8 {
                if active == 0 {
                    if !atStart && anchored { return false }
                    if let s = single {
                        if b != s {
                            if useWord { prevIsWord = wordMask.contains(b) }
                            atStart = false
                            continue
                        }
                    } else if canPrefilter && !startMask.contains(b) {
                        if useWord { prevIsWord = wordMask.contains(b) }
                        atStart = false
                        continue
                    }
                }
                if atStart || !anchored { active |= startClosure }
                if hasAssertions {
                    let curIsWord = useWord && wordMask.contains(b)
                    if (active & aMask) != 0 {
                        active = resolveAssertions(active, atStart: atStart, atEnd: false, isBoundary: prevIsWord != curIsWord)
                    }
                    prevIsWord = curIsWord
                }
                if (active & 1) != 0 { return true }
                var matching = active & byteAccept[Int(b)]
                var next: UInt64 = 0
                while matching != 0 {
                    let pc = matching.trailingZeroBitCount
                    matching &= matching &- 1
                    next |= contClosure[pc]
                }
                active = next
                atStart = false
            }
            if atStart || !anchored { active |= startClosure }
            if hasAssertions && (active & aMask) != 0 {
                active = resolveAssertions(active, atStart: atStart, atEnd: true, isBoundary: prevIsWord)
            }
            return (active & 1) != 0
        }

        func matchesUnicode(_ input: String) -> Bool {
            var active: UInt64 = 0
            var prevIsWord = false
            var atStart = true
            let byteAccept = self.byteAccept
            let contClosure = self.contClosure
            let startClosure = self.startClosure
            let wordMask = AsciiMask.word
            let anchored = self.anchoredStart
            let aMask = self.assertionMask
            let hasAssertions = !assertions.isEmpty

            for scalar in input.unicodeScalars {
                if active == 0 && !atStart && anchored { return false }
                if atStart || !anchored { active |= startClosure }
                let value = scalar.value
                let isAscii = value < 128
                if hasAssertions {
                    let curIsWord = isAscii && wordMask.contains(UInt8(value))
                    if (active & aMask) != 0 {
                        active = resolveAssertions(active, atStart: atStart, atEnd: false, isBoundary: prevIsWord != curIsWord)
                    }
                    prevIsWord = curIsWord
                }
                if (active & 1) != 0 { return true }
                var next: UInt64 = 0
                if isAscii {
                    var matching = active & byteAccept[Int(value)]
                    while matching != 0 {
                        let pc = matching.trailingZeroBitCount
                        matching &= matching &- 1
                        next |= contClosure[pc]
                    }
                } else {
                    for entry in nonAsciiChars where (active & entry.bit) != 0 {
                        if entry.predicate.accepts(value) { next |= entry.contClosure }
                    }
                }
                active = next
                atStart = false
            }
            if atStart || !anchored { active |= startClosure }
            if hasAssertions && (active & aMask) != 0 {
                active = resolveAssertions(active, atStart: atStart, atEnd: true, isBoundary: prevIsWord)
            }
            return (active & 1) != 0
        }
    }

    final class Program {
        let instructions: [Instruction]
        let start: Int
        let slotCount: Int
        let hasWordAssertions: Bool
        let stepsPerPosition: Int
        let hasNullableRepetition: Bool
        let expandedBytes: Int
        let predMasks: [AsciiMask]
        let startMask: AsciiMask
        let startCanAcceptNonAscii: Bool
        let startPredicates: [Predicate]
        let anchoredStart: Bool
        let canAcceptEmpty: Bool
        let literalPrefix: [UInt8]
        let requiredByte: UInt8?
        let requiredRange: (UInt8, UInt8)?
        let requiredMask: AsciiMask?
        let filterRange: (UInt8, UInt8)?
        let filterMask: AsciiMask?
        let filterPred: Predicate?
        let filterCanNonAscii: Bool
        let literalAlts: LiteralAltsPlan?
        let atomSeq: AtomSeqPlan?
        let bitset64: BitsetNFA64?

        func admits(inputBytes: Int) -> Bool {
            inputBytes <= inputLimit && (inputBytes + 1) * (expandedBytes + 1) <= workLimit
        }

        @inline(__always)
        func canStart(_ scalar: UInt32) -> Bool {
            if scalar < 128 { return startMask.contains(UInt8(scalar)) }
            if !startCanAcceptNonAscii { return false }
            for pred in startPredicates where pred.accepts(scalar) { return true }
            return false
        }

        init(_ tree: PatternNode, expandedBytes: Int, capturedGroups: Int? = nil) {
            self.expandedBytes = expandedBytes
            hasNullableRepetition = LoomRegex.hasNullableRepetition(tree)
            var program: [Instruction] = [.accept]
            if let capturedGroups {
                program.append(.save(1, 0))
                let body = LoomRegex.compile(tree, next: 1, program: &program, captures: true)
                start = program.count
                program.append(.save(0, body))
                slotCount = (min(capturedGroups, maxGroups) + 1) * 2
            } else {
                start = LoomRegex.compile(tree, next: 0, program: &program, captures: false)
                slotCount = 0
            }
            instructions = program
            stepsPerPosition = program.reduce(1) { steps, instruction in
                if case .split = instruction { return steps + 2 }
                return steps + 1
            }
            hasWordAssertions = program.contains {
                if case let .assertion(test, _) = $0 { return test == .boundary || test == .interior }
                return false
            }

            var masks = [AsciiMask](repeating: .empty, count: program.count)
            for pc in 0..<program.count {
                if case let .character(pred, _) = program[pc] {
                    masks[pc] = pred.asciiMask()
                }
            }
            predMasks = masks

            var visited = [Bool](repeating: false, count: program.count)
            var stack: [Int] = [start]
            var sMask = AsciiMask.empty
            var sNonAscii = false
            var sPreds: [Predicate] = []
            var emptyReach = false
            while let pc = stack.popLast() {
                if visited[pc] { continue }
                visited[pc] = true
                switch program[pc] {
                case .accept:
                    emptyReach = true
                case let .character(pred, _):
                    sMask = sMask.union(masks[pc])
                    if pred.canAcceptNonAscii {
                        sNonAscii = true
                        sPreds.append(pred)
                    }
                case let .split(first, second), let .loop(first, second):
                    stack.append(first)
                    stack.append(second)
                case let .enterLoop(branch, _):
                    stack.append(branch)
                case let .assertion(_, continuation):
                    stack.append(continuation)
                case let .save(_, continuation):
                    stack.append(continuation)
                }
            }
            startMask = sMask
            startCanAcceptNonAscii = sNonAscii
            startPredicates = sPreds
            canAcceptEmpty = emptyReach
            anchoredStart = LoomRegex.isAnchoredStart(program: program, start: start)
            literalPrefix = LoomRegex.extractLiteralPrefix(tree)
            let req = LoomRegex.pickRequiredFilter(tree)
            requiredByte = req.byte
            requiredMask = req.mask
            requiredRange = req.mask?.contiguousRange
            var fPred: Predicate? = nil
            var fMask: AsciiMask? = nil
            var fRange: (UInt8, UInt8)? = nil
            var fNonAscii = false
            var lAlts: LiteralAltsPlan? = nil
            var aSeq: AtomSeqPlan? = nil
            if !hasNullableRepetition {
                if capturedGroups == nil, let (p, m, n) = LoomRegex.matchRepeatOnly(tree) {
                    fPred = p; fMask = m; fRange = n ? nil : m.contiguousRange; fNonAscii = n
                } else if capturedGroups == nil, let alt = LoomRegex.buildLiteralAltsPlan(tree) {
                    lAlts = alt
                } else if let seq = LoomRegex.buildAtomSeqPlan(tree, captures: capturedGroups != nil) {
                    aSeq = seq
                }
            }
            filterPred = fPred
            filterMask = fMask
            filterRange = fRange
            filterCanNonAscii = fNonAscii
            literalAlts = lAlts
            atomSeq = aSeq
            let hasFast = fMask != nil || lAlts != nil
            bitset64 = hasFast ? nil : BitsetNFA64(
                instructions: program, start: start, predMasks: masks,
                startMask: sMask, anchoredStart: anchoredStart, canAcceptEmpty: emptyReach
            )
        }
    }

    private static func matchRepeatOnly(_ tree: PatternNode) -> (Predicate, AsciiMask, Bool)? {
        guard case let .sequence(nodes) = tree, nodes.count == 3,
              case .assertion(.start) = nodes[0],
              case .assertion(.end) = nodes[2],
              case let .repeatNode(body, .zeroOrMore) = nodes[1] else { return nil }
        var inner = body
        while true {
            if case let .repeatNode(sub, _) = inner { inner = sub }
            else if case let .group(_, sub) = inner { inner = sub }
            else if case let .sequence(sub) = inner, sub.count == 1 { inner = sub[0] }
            else { break }
        }
        guard case let .character(pred) = inner else { return nil }
        return (pred, pred.asciiMask(), pred.canAcceptNonAscii)
    }

    private static func buildLiteralAltsPlan(_ tree: PatternNode) -> LiteralAltsPlan? {
        var nodes: [PatternNode] = []
        if case let .sequence(seq) = tree {
            nodes = seq
        } else {
            nodes = [tree]
        }
        var prefixBoundary = false
        var suffixBoundary = false
        var anchoredStart = false
        var anchoredEnd = false
        var lo = 0
        var hi = nodes.count
        while lo < hi {
            if case let .assertion(a) = nodes[lo] {
                if a == .start { anchoredStart = true }
                else if a == .boundary { prefixBoundary = true }
                else { return nil }
                lo += 1
            } else {
                break
            }
        }
        while hi > lo {
            if case let .assertion(a) = nodes[hi - 1] {
                if a == .end { anchoredEnd = true }
                else if a == .boundary { suffixBoundary = true }
                else { return nil }
                hi -= 1
            } else {
                break
            }
        }
        guard hi - lo == 1 else { return nil }
        var body = nodes[lo]
        while case let .group(_, inner) = body { body = inner }
        let branches: [PatternNode]
        if case let .alternatives(bs) = body {
            branches = bs
        } else {
            return nil
        }
        var alts: [[UInt8]] = []
        var firstMask = AsciiMask.empty
        for branch in branches {
            var bytes: [UInt8] = []
            if !extractExactLiteralBytes(branch, into: &bytes) || bytes.isEmpty { return nil }
            firstMask.insert(Int(bytes[0]))
            alts.append(bytes)
        }
        guard !alts.isEmpty else { return nil }
        return LiteralAltsPlan(
            prefixBoundary: prefixBoundary,
            suffixBoundary: suffixBoundary,
            anchoredStart: anchoredStart,
            anchoredEnd: anchoredEnd,
            alts: alts,
            firstMask: firstMask
        )
    }

    private static func extractExactLiteralBytes(_ node: PatternNode, into out: inout [UInt8]) -> Bool {
        switch node {
        case let .character(.scalar(v)) where v < 128:
            out.append(UInt8(v))
            return true
        case let .sequence(nodes):
            for n in nodes {
                if !extractExactLiteralBytes(n, into: &out) { return false }
            }
            return true
        case let .group(_, body):
            return extractExactLiteralBytes(body, into: &out)
        default:
            return false
        }
    }

    private static func flattenAtomSeq(
        _ node: PatternNode,
        atoms: inout [Atom],
        groups: inout [AtomGroup],
        anchoredStart: inout Bool,
        anchoredEnd: inout Bool,
        captures: Bool,
        isLeading: Bool,
        isTrailing: Bool
    ) -> Bool {
        switch node {
        case let .assertion(test):
            if test == .start && isLeading && atoms.isEmpty {
                anchoredStart = true
                return true
            }
            if test == .end && isTrailing {
                anchoredEnd = true
                return true
            }
            return false
        case let .character(pred):
            atoms.append(Atom(pred, min: 1, max: 1))
            return true
        case let .repeatNode(body, rep):
            guard case let .character(pred) = body else { return false }
            atoms.append(Atom(pred, min: rep == .oneOrMore ? 1 : 0, max: rep == .optional ? 1 : nil))
            return true
        case let .counted(body, minimum, maximum):
            guard case let .character(pred) = body else { return false }
            if maximum == 0 { return false }
            atoms.append(Atom(pred, min: minimum, max: maximum))
            return true
        case let .sequence(nodes):
            if nodes.isEmpty { return false }
            for (idx, child) in nodes.enumerated() {
                if !flattenAtomSeq(
                    child,
                    atoms: &atoms,
                    groups: &groups,
                    anchoredStart: &anchoredStart,
                    anchoredEnd: &anchoredEnd,
                    captures: captures,
                    isLeading: isLeading && idx == 0,
                    isTrailing: isTrailing && idx == nodes.count - 1
                ) {
                    return false
                }
            }
            return true
        case let .group(index, body):
            let s = atoms.count
            if !flattenAtomSeq(
                body,
                atoms: &atoms,
                groups: &groups,
                anchoredStart: &anchoredStart,
                anchoredEnd: &anchoredEnd,
                captures: captures,
                isLeading: isLeading,
                isTrailing: isTrailing
            ) {
                return false
            }
            if captures && index <= maxGroups {
                if atoms.count == s { return false }
                groups.append(AtomGroup(group: index, startAtom: s, endAtom: atoms.count))
            }
            return true
        default:
            return false
        }
    }

    private static func buildAtomSeqPlan(_ tree: PatternNode, captures: Bool) -> AtomSeqPlan? {
        var atoms: [Atom] = []
        var groups: [AtomGroup] = []
        var anchoredStart = false
        var anchoredEnd = false
        guard flattenAtomSeq(
            tree,
            atoms: &atoms,
            groups: &groups,
            anchoredStart: &anchoredStart,
            anchoredEnd: &anchoredEnd,
            captures: captures,
            isLeading: true,
            isTrailing: true
        ), atoms.contains(where: { $0.min >= 1 }) else { return nil }

        var allAsciiOnly = true
        for i in atoms.indices {
            let cur = atoms[i]
            if cur.canAcceptNonAscii { allAsciiOnly = false }
            if i + 1 < atoms.count && (cur.min != 1 || cur.max != 1) {
                var followMask = AsciiMask.empty
                var followNonAscii = false
                for j in (i + 1)..<atoms.count {
                    let nxt = atoms[j]
                    followMask = followMask.union(nxt.mask)
                    if nxt.canAcceptNonAscii { followNonAscii = true }
                    if nxt.min >= 1 { break }
                }
                if cur.mask.intersects(followMask) || (cur.canAcceptNonAscii && followNonAscii) {
                    return nil
                }
            }
        }

        var prefix: [UInt8] = []
        for a in atoms {
            guard a.min == 1, a.max == 1, let lit = a.literalByte else { break }
            prefix.append(lit)
        }

        var anchorAtom = -1
        var anchorByte: UInt8? = nil
        if !anchoredStart && prefix.isEmpty && atoms.count >= 2 && atoms[0].min >= 1 {
            let a1 = atoms[1]
            if a1.min == 1, a1.max == 1, let lit = a1.literalByte, !atoms[0].acceptsByte(lit) {
                anchorAtom = 1
                anchorByte = lit
            }
        }
        if !anchoredStart && prefix.isEmpty && anchorAtom < 0, let mx = atoms[0].max, mx != atoms[0].min, mx > 32 {
            return nil
        }

        return AtomSeqPlan(
            atoms: atoms, groups: groups, anchoredStart: anchoredStart, anchoredEnd: anchoredEnd,
            literalPrefix: prefix, anchorAtom: anchorAtom, anchorByte: anchorByte,
            allAsciiOnly: allAsciiOnly
        )
    }

    private static func isAnchoredStart(program: [Instruction], start: Int) -> Bool {
        var visited = [Bool](repeating: false, count: program.count)
        var stack: [Int] = [start]
        while let pc = stack.popLast() {
            if visited[pc] { continue }
            visited[pc] = true
            switch program[pc] {
            case .assertion(.start, _):
                continue
            case let .save(_, continuation):
                stack.append(continuation)
            case let .split(first, second), let .loop(first, second):
                stack.append(first)
                stack.append(second)
            case let .enterLoop(branch, _):
                stack.append(branch)
            case .accept, .character, .assertion:
                return false
            }
        }
        return true
    }

    private static func extractLiteralPrefix(_ node: PatternNode) -> [UInt8] {
        var out: [UInt8] = []
        appendLiteralPrefix(node, into: &out)
        return out
    }

    @discardableResult
    private static func appendLiteralPrefix(_ node: PatternNode, into out: inout [UInt8]) -> Bool {
        switch node {
        case let .character(.scalar(value)) where value < 128:
            out.append(UInt8(value))
            return true
        case let .group(_, body):
            return appendLiteralPrefix(body, into: &out)
        case let .sequence(nodes):
            for child in nodes {
                if !appendLiteralPrefix(child, into: &out) { return false }
            }
            return true
        case let .repeatNode(body, .oneOrMore):
            _ = appendLiteralPrefix(body, into: &out)
            return false
        case let .counted(body, minimum, maximum):
            if minimum <= 0 { return false }
            if maximum == minimum {
                for _ in 0..<minimum {
                    if !appendLiteralPrefix(body, into: &out) { return false }
                }
                return true
            }
            _ = appendLiteralPrefix(body, into: &out)
            return false
        default:
            return false
        }
    }

    private static func collectRequiredFilters(_ node: PatternNode, bytes: inout [UInt8], masks: inout [AsciiMask]) {
        switch node {
        case let .character(pred):
            if case let .scalar(value) = pred, value < 128 {
                bytes.append(UInt8(value))
            } else if !pred.canAcceptNonAscii {
                let m = pred.asciiMask()
                if !m.isEmpty && !m.isFull { masks.append(m) }
            }
        case let .group(_, body):
            collectRequiredFilters(body, bytes: &bytes, masks: &masks)
        case let .sequence(nodes):
            for child in nodes { collectRequiredFilters(child, bytes: &bytes, masks: &masks) }
        case let .repeatNode(body, .oneOrMore):
            collectRequiredFilters(body, bytes: &bytes, masks: &masks)
        case let .counted(body, minimum, _) where minimum >= 1:
            collectRequiredFilters(body, bytes: &bytes, masks: &masks)
        default:
            break
        }
    }

    private static func requiredBytePriority(_ b: UInt8) -> Int {
        if b == 64 || b == 35 || b == 58 || b == 47 || b == 45 || b == 46 { return 4 }
        if (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || (b >= 48 && b <= 57) || b == 32 { return 1 }
        return 3
    }

    private static func pickRequiredFilter(_ tree: PatternNode) -> (byte: UInt8?, mask: AsciiMask?) {
        var bytes: [UInt8] = []
        var masks: [AsciiMask] = []
        collectRequiredFilters(tree, bytes: &bytes, masks: &masks)
        var bestByte: UInt8? = nil
        if let first = bytes.first {
            var best = first
            var bestScore = requiredBytePriority(first)
            for b in bytes.dropFirst() {
                let s = requiredBytePriority(b)
                if s > bestScore {
                    best = b
                    bestScore = s
                }
            }
            bestByte = best
        }
        var bestMask: AsciiMask? = nil
        if bestByte == nil, let first = masks.first {
            var best = first
            var bestCount = first.count
            for m in masks.dropFirst() {
                let c = m.count
                if c < bestCount {
                    best = m
                    bestCount = c
                }
            }
            if bestCount <= 20 { bestMask = best }
        }
        return (bestByte, bestMask)
    }

    static func evaluationCost(inputBytes: Int, pattern: String) -> Int {
        guard inputBytes <= inputLimit, pattern.utf8.count <= patternLimit else { return 0 }
        var width = pattern.utf8.count
        if pattern.utf8.contains(UInt8(ascii: "{")) {
            var parser = Pattern(pattern)
            if parser.expression() != nil, parser.current == nil { width = parser.expandedBytes }
        }
        let work = (inputBytes + 1) * (width + 1)
        return work <= workLimit ? work : 0
    }

    static func filter(_ pattern: String) -> Program? {
        guard pattern.utf8.count <= patternLimit else { return nil }
        var parser = Pattern(pattern)
        guard let tree = parser.expression(), parser.current == nil else { return nil }
        return Program(.sequence([.assertion(.start), .repeatNode(tree, .zeroOrMore), .assertion(.end)]), expandedBytes: parser.expandedBytes)
    }

    static func matches(_ input: String, program: Program) -> Bool {
        let utf8 = input.utf8
        if let (lo, hi) = program.filterRange {
            for b in utf8 {
                if b < lo || b > hi { return false }
            }
            return true
        }
        if !program.filterCanNonAscii, let mask = program.filterMask {
            for b in utf8 {
                if b >= 128 || !mask.contains(b) { return false }
            }
            return true
        }
        if program.filterCanNonAscii, let pred = program.filterPred, let mask = program.filterMask {
            let scalars = input.unicodeScalars
            var idx = utf8.startIndex
            let endIdx = utf8.endIndex
            while idx < endIdx {
                let b = utf8[idx]
                if b < 128 {
                    if !mask.contains(b) { return false }
                    idx = utf8.index(after: idx)
                } else {
                    if !pred.accepts(scalars[idx].value) { return false }
                    idx = scalars.index(after: idx)
                }
            }
            return true
        }
        if utf8.count >= 24 {
            if let req = program.requiredByte, !utf8.contains(req) { return false }
            if let (lo, hi) = program.requiredRange {
                if !containsByteRange(utf8, lo: lo, hi: hi) { return false }
            } else if let mask = program.requiredMask, !containsAsciiMask(utf8, mask: mask) {
                return false
            }
        }
        if let alts = program.literalAlts {
            return alts.matches(utf8)
        }
        if let seq = program.atomSeq, let matched = seq.matches(input) {
            return matched
        }
        if let nfa = program.bitset64 {
            return isAllAscii(utf8) ? nfa.matchesAscii(utf8) : nfa.matchesUnicode(input)
        }
        let start = program.start
        let instructions = program.instructions
        let view = input.unicodeScalars
        var index = view.startIndex
        if case let .character(.scalar(value), _) = instructions[start], value < 128 {
            guard let first = utf8.firstIndex(of: UInt8(value)) else { return false }
            index = first
        }
        let anchored = program.anchoredStart
        var visited = [Int](repeating: -1, count: instructions.count)
        var pending: [Int] = []
        var next: [Int] = []
        pending.reserveCapacity(min(instructions.count, 32))
        next.reserveCapacity(min(instructions.count, 32))
        let endIndex = view.endIndex
        var generation = 0
        var prevScalar: UInt32?
        pending.append(start)
        while true {
            let atEnd = index == endIndex
            let scalarValue: UInt32 = atEnd ? 0 : view[index].value
            while let pc = pending.popLast() {
                guard visited[pc] != generation else { continue }
                visited[pc] = generation
                switch instructions[pc] {
                case .accept:
                    return true
                case let .split(first, second), let .loop(first, second):
                    pending.append(first)
                    pending.append(second)
                case let .enterLoop(branch, _):
                    pending.append(branch)
                case let .assertion(test, continuation):
                    if test.accepts(left: prevScalar, right: atEnd ? nil : scalarValue) { pending.append(continuation) }
                case let .save(_, continuation):
                    pending.append(continuation)
                case let .character(predicate, continuation):
                    if !atEnd {
                        let matched = scalarValue < 128 ? program.predMasks[pc].contains(UInt8(scalarValue)) : predicate.accepts(scalarValue)
                        if matched { next.append(continuation) }
                    }
                }
            }
            if atEnd { break }
            if anchored {
                if next.isEmpty { return false }
            } else {
                next.append(start)
            }
            swap(&pending, &next)
            prevScalar = scalarValue
            view.formIndex(after: &index)
            generation += 1
        }
        return false
    }

    package static func extract(_ input: String, pattern: String, group: Int = 0, cache: ProgramCache? = nil) -> String? {
        guard let list = findAll(input, pattern: pattern, limit: 1, group: group, firstMatchOnly: true, cache: cache) else { return nil }
        return list.first
    }

    package static func findAll(_ input: String, pattern: String, limit: Int = 32, group: Int = 0, firstMatchOnly: Bool = false, cache: ProgramCache? = nil) -> [String]? {
        guard group >= 0, group <= maxGroups,
              let compiled = program(for: pattern, input: input, captures: true, cache: cache) else { return nil }
        guard group * 2 + 1 < compiled.slotCount else { return [] }
        let utf8 = input.utf8
        let cap = max(1, min(limit, maxMatches))
        var results: [String] = []
        if let plan = compiled.atomSeq {
            if utf8.count >= 24, plan.anchorByte == nil, plan.literalPrefix.isEmpty {
                if let req = compiled.requiredByte, !utf8.contains(req) { return [] }
                if let (lo, hi) = compiled.requiredRange {
                    if !containsByteRange(utf8, lo: lo, hi: hi) { return [] }
                } else if let mask = compiled.requiredMask, !containsAsciiMask(utf8, mask: mask) {
                    return []
                }
            }
            if !firstMatchOnly { results.reserveCapacity(min(cap, 8)) }
            let scalars = plan.allAsciiOnly ? nil : input.unicodeScalars
            var searchIdx = utf8.startIndex
            let endIdx = utf8.endIndex
            var budget = max(workLimit, utf8.count * 8)
            var fellBack = false
            while searchIdx <= endIdx && results.count < cap {
                switch plan.findMatch(utf8, scalars: scalars, from: searchIdx, group: group, budget: &budget) {
                case let .matched(_, mEnd, gStart, gEnd):
                    results.append(String(input.unicodeScalars[gStart..<gEnd]))
                    if firstMatchOnly { return results }
                    if mEnd > searchIdx {
                        searchIdx = mEnd
                    } else {
                        if searchIdx == endIdx { return results }
                        searchIdx = input.unicodeScalars.index(after: searchIdx)
                    }
                case .noMatch:
                    return results
                case .fallback:
                    results.removeAll()
                    fellBack = true
                }
                if fellBack { break }
            }
            if !fellBack { return results }
        }
        if utf8.count >= 24 {
            if let req = compiled.requiredByte, !utf8.contains(req) { return [] }
            if let (lo, hi) = compiled.requiredRange {
                if !containsByteRange(utf8, lo: lo, hi: hi) { return [] }
            } else if let mask = compiled.requiredMask, !containsAsciiMask(utf8, mask: mask) {
                return []
            }
        }
        let scalars = Array(input.unicodeScalars)
        var workRemaining = max(workLimit, (scalars.count + 1) * compiled.stepsPerPosition * 2 + 1)
        var searchFrom = 0
        let resultSlot = group == 0 ? 0 : 2
        var scratch = SearchScratch(programCount: compiled.instructions.count, group: group)
        while searchFrom <= scalars.count && results.count < cap && workRemaining > 0 {
            guard let matched = searchNext(scalars: scalars, from: searchFrom, compiled: compiled, scratch: &scratch, workRemaining: &workRemaining) else {
                break
            }
            let fullStart = Int(matched[0])
            let fullEnd = Int(matched[1])
            let gStart = Int(matched[resultSlot])
            let gEnd = Int(matched[resultSlot + 1])
            if gStart >= 0, gEnd >= gStart, gEnd <= scalars.count {
                results.append(String(String.UnicodeScalarView(scalars[gStart..<gEnd])))
            } else if group == 0, fullStart >= 0, fullEnd >= fullStart, fullEnd <= scalars.count {
                results.append(String(String.UnicodeScalarView(scalars[fullStart..<fullEnd])))
            }
            if firstMatchOnly { break }
            if fullEnd > fullStart {
                searchFrom = fullEnd
            } else {
                searchFrom = max(searchFrom, fullStart) + 1
            }
        }
        return results
    }

    fileprivate final class ProgramEntry {
        let pattern: [UInt8]
        let captures: Bool
        let expandedBytes: Int
        let value: Program?

        init(pattern: [UInt8], captures: Bool, expandedBytes: Int, value: Program?) {
            self.pattern = pattern
            self.captures = captures
            self.expandedBytes = expandedBytes
            self.value = value
        }
    }

    package final class ProgramCache {
        static let capacity = 64
        private let lock = NSLock()
        private var entries: [ProgramEntry?] = []

        fileprivate func lookupEntry(_ pUtf8: String.UTF8View, patternBytes: Int, captures: Bool, index: Int) -> ProgramEntry? {
            lock.lock()
            let entry = entries.isEmpty ? nil : entries[index]
            lock.unlock()
            guard let entry, entry.captures == captures, entry.pattern.count == patternBytes, entry.pattern.elementsEqual(pUtf8) else { return nil }
            return entry
        }

        fileprivate func store(_ program: Program?, expandedBytes: Int, for pUtf8: String.UTF8View, captures: Bool, index: Int) {
            let entry = ProgramEntry(pattern: Array(pUtf8), captures: captures, expandedBytes: expandedBytes, value: program)
            lock.lock()
            if entries.isEmpty { entries = [ProgramEntry?](repeating: nil, count: Self.capacity) }
            entries[index] = entry
            lock.unlock()
        }
    }

    private static func program(for pattern: String, input: String, captures: Bool, cache: ProgramCache?) -> Program? {
        let inputBytes = input.utf8.count
        let pUtf8 = pattern.utf8
        let patternBytes = pUtf8.count
        guard patternBytes <= patternLimit, inputBytes <= inputLimit,
              (inputBytes + 1) * (patternBytes + 1) <= workLimit else { return nil }
        let index = cache.map { _ in (pattern.hashValue ^ (captures ? 1 : 0)) & (ProgramCache.capacity - 1) }
        if let cache, let index, let entry = cache.lookupEntry(pUtf8, patternBytes: patternBytes, captures: captures, index: index) {
            if entry.expandedBytes < 0 { return nil }
            if (inputBytes + 1) * (entry.expandedBytes + 1) > workLimit { return nil }
            if let cached = entry.value { return cached }
        }
        var parser = Pattern(pattern)
        guard let tree = parser.expression(), parser.current == nil else {
            if let cache, let index { cache.store(nil, expandedBytes: -1, for: pUtf8, captures: captures, index: index) }
            return nil
        }
        if (inputBytes + 1) * (parser.expandedBytes + 1) > workLimit {
            if let cache, let index { cache.store(nil, expandedBytes: parser.expandedBytes, for: pUtf8, captures: captures, index: index) }
            return nil
        }
        let compiled = Program(tree, expandedBytes: parser.expandedBytes, capturedGroups: captures ? parser.groupCount : nil)
        if let cache, let index { cache.store(compiled, expandedBytes: parser.expandedBytes, for: pUtf8, captures: captures, index: index) }
        return compiled
    }

    private static func saveCapture(_ slot: Int, position: Int, groupStartSlot: Int, slots: inout CaptureSlots) {
        if slot < 2 {
            slots[slot] = Int16(position)
        } else if slot == groupStartSlot {
            slots[2] = Int16(position)
        } else if slot == groupStartSlot + 1 {
            slots[3] = Int16(position)
        }
    }

    private static func addThread(
        _ thread: Thread,
        position: Int,
        scalars: [Unicode.Scalar],
        program: [Instruction],
        groupStartSlot: Int,
        into list: inout [Thread],
        stack: inout [Thread],
        visited: inout [Int],
        generation: Int,
        workRemaining: inout Int
    ) {
        stack.removeAll(keepingCapacity: true)
        stack.append(thread)
        while var t = stack.popLast() {
            workRemaining -= 1
            if workRemaining <= 0 { return }
            if visited[t.pc] == generation { continue }
            visited[t.pc] = generation
            switch program[t.pc] {
            case let .split(first, second):
                stack.append(Thread(pc: second, slots: t.slots))
                stack.append(Thread(pc: first, slots: t.slots))
            case let .loop(first, second):
                stack.append(Thread(pc: second, slots: t.slots))
                stack.append(Thread(pc: first, slots: t.slots))
            case let .enterLoop(branch, _):
                t.pc = branch
                stack.append(t)
            case let .assertion(test, continuation):
                let left = position > 0 ? scalars[position - 1].value : nil
                let right = position < scalars.count ? scalars[position].value : nil
                if test.accepts(left: left, right: right) {
                    t.pc = continuation
                    stack.append(t)
                }
            case let .save(slot, continuation):
                saveCapture(slot, position: position, groupStartSlot: groupStartSlot, slots: &t.slots)
                t.pc = continuation
                stack.append(t)
            case .accept, .character:
                list.append(t)
            }
        }
    }

    private struct LoopActivation: Hashable {
        let loop: Int
        let position: Int
    }

    private struct EvaluationKey: Hashable {
        let pc: Int
        let position: Int
        let active: [LoopActivation]
    }

    private struct MatchOutcome {
        var slots: CaptureSlots
        var written: UInt8
    }

    private final class ProgramEvaluation {
        private enum Frame {
            case passthrough(EvaluationKey)
            case split(EvaluationKey, Int)
            case loop(EvaluationKey, Int)
            case save(EvaluationKey, Int, Int)
        }

        private struct State {
            let pc: Int
            let position: Int
            let active: [LoopActivation]
        }

        let scalars: [Unicode.Scalar]
        let program: [Instruction]
        let groupStartSlot: Int
        var workRemaining: Int
        private var memo: [EvaluationKey: MatchOutcome?] = [:]
        private var entering: Set<EvaluationKey> = []

        init(scalars: [Unicode.Scalar], program: [Instruction], groupStartSlot: Int, workRemaining: Int) {
            self.scalars = scalars
            self.program = program
            self.groupStartSlot = groupStartSlot
            self.workRemaining = workRemaining
        }

        private func captureIndex(_ slot: Int) -> Int? {
            if slot < 2 { return slot }
            if slot == groupStartSlot { return 2 }
            if slot == groupStartSlot + 1 { return 3 }
            return nil
        }

        private func write(_ slot: Int, position: Int, outcome: MatchOutcome) -> MatchOutcome {
            guard let index = captureIndex(slot), outcome.written & (1 << UInt8(index)) == 0 else { return outcome }
            var made = outcome
            made.slots[index] = Int16(position)
            made.written |= 1 << UInt8(index)
            return made
        }

        private func activeLoops(_ active: [LoopActivation], at position: Int) -> [LoopActivation] {
            var seen = Set<Int>()
            return active.filter { $0.position == position && seen.insert($0.loop).inserted }.sorted { $0.loop < $1.loop }
        }

        private func key(_ state: State) -> EvaluationKey {
            EvaluationKey(pc: state.pc, position: state.position, active: activeLoops(state.active, at: state.position))
        }

        func evaluate(_ pc: Int, position: Int, active activeInput: [LoopActivation]) -> MatchOutcome? {
            var pending: State? = State(pc: pc, position: position, active: activeInput)
            var frames: [Frame] = []
            var result: MatchOutcome?
            while true {
                if let state = pending {
                    let key = key(state)
                    if let cached = memo[key] {
                        pending = nil
                        result = cached
                        continue
                    }
                    if entering.contains(key) || workRemaining <= 0 {
                        pending = nil
                        result = nil
                        continue
                    }
                    workRemaining -= 1
                    entering.insert(key)
                    switch program[state.pc] {
                    case .accept:
                        entering.remove(key)
                        result = MatchOutcome(slots: .init(repeating: -1), written: 0)
                        memo[key] = result
                        pending = nil
                    case let .character(predicate, continuation):
                        if state.position < scalars.count, predicate.accepts(scalars[state.position].value) {
                            frames.append(.passthrough(key))
                            pending = State(pc: continuation, position: state.position + 1, active: key.active)
                        } else {
                            entering.remove(key)
                            result = nil
                            memo[key] = result
                            pending = nil
                        }
                    case let .split(first, second):
                        frames.append(.split(key, second))
                        pending = State(pc: first, position: state.position, active: key.active)
                    case let .loop(first, second):
                        if key.active.contains(where: { $0.loop == state.pc }) {
                            frames.append(.passthrough(key))
                            pending = State(pc: second, position: state.position, active: key.active)
                        } else {
                            var active = key.active
                            active.append(LoopActivation(loop: state.pc, position: state.position))
                            frames.append(.loop(key, second))
                            pending = State(pc: first, position: state.position, active: active)
                        }
                    case let .enterLoop(branch, loop):
                        var active = key.active
                        active.append(LoopActivation(loop: loop, position: state.position))
                        frames.append(.passthrough(key))
                        pending = State(pc: branch, position: state.position, active: active)
                    case let .assertion(test, continuation):
                        let left = state.position > 0 ? scalars[state.position - 1].value : nil
                        let right = state.position < scalars.count ? scalars[state.position].value : nil
                        if test.accepts(left: left, right: right) {
                            frames.append(.passthrough(key))
                            pending = State(pc: continuation, position: state.position, active: key.active)
                        } else {
                            entering.remove(key)
                            result = nil
                            memo[key] = result
                            pending = nil
                        }
                    case let .save(slot, continuation):
                        frames.append(.save(key, slot, state.position))
                        pending = State(pc: continuation, position: state.position, active: key.active)
                    }
                    continue
                }

                guard let frame = frames.popLast() else { return result }
                switch frame {
                case let .passthrough(key):
                    entering.remove(key)
                    memo[key] = result
                case let .split(key, second):
                    if result != nil {
                        entering.remove(key)
                        memo[key] = result
                    } else {
                        frames.append(.passthrough(key))
                        pending = State(pc: second, position: key.position, active: key.active)
                    }
                case let .loop(key, second):
                    if result != nil {
                        entering.remove(key)
                        memo[key] = result
                    } else {
                        frames.append(.passthrough(key))
                        pending = State(pc: second, position: key.position, active: key.active)
                    }
                case let .save(key, slot, position):
                    entering.remove(key)
                    if let outcome = result {
                        result = write(slot, position: position, outcome: outcome)
                    }
                    memo[key] = result
                }
            }
        }
    }

    private static func matchesPrefixScalars(_ scalars: [Unicode.Scalar], at pos: Int, prefix: [UInt8]) -> Bool {
        let plen = prefix.count
        if pos + plen > scalars.count { return false }
        for i in 0..<plen {
            if scalars[pos + i].value != UInt32(prefix[i]) { return false }
        }
        return true
    }

    private static func searchNextStateMachine(
        scalars: [Unicode.Scalar],
        from origin: Int,
        compiled: Program,
        scratch: inout SearchScratch,
        workRemaining: inout Int
    ) -> CaptureSlots? {
        scratch.current.removeAll(keepingCapacity: true)
        let program = compiled.instructions
        let predMasks = compiled.predMasks
        let prefix = compiled.literalPrefix
        let hasPrefix = !prefix.isEmpty
        let prefix0 = hasPrefix ? UInt32(prefix[0]) : 0
        let canSkipStart = !compiled.canAcceptEmpty && (!compiled.startMask.isFull || !compiled.startCanAcceptNonAscii)
        var best: CaptureSlots?
        let scalarCount = scalars.count

        var position = origin
        while position <= scalarCount && workRemaining > 0 {
            if best == nil && scratch.current.isEmpty {
                if position > 0 && compiled.anchoredStart { break }
                if hasPrefix && !compiled.canAcceptEmpty {
                    let limit = scalarCount - prefix.count
                    var found = -1
                    var p = position
                    while p <= limit {
                        if scalars[p].value == prefix0 && (prefix.count == 1 || matchesPrefixScalars(scalars, at: p, prefix: prefix)) {
                            found = p
                            break
                        }
                        p += 1
                    }
                    if found < 0 { break }
                    position = found
                } else if canSkipStart {
                    var p = position
                    while p < scalarCount && !compiled.canStart(scalars[p].value) {
                        p += 1
                    }
                    if p >= scalarCount { break }
                    position = p
                }
            }
            let startGen = scratch.generation
            scratch.generation += 1
            for thread in scratch.current { scratch.visited[thread.pc] = startGen }
            if best == nil {
                addThread(
                    Thread(pc: compiled.start),
                    position: position,
                    scalars: scalars,
                    program: program,
                    groupStartSlot: scratch.groupStartSlot,
                    into: &scratch.current,
                    stack: &scratch.stack,
                    visited: &scratch.visited,
                    generation: startGen,
                    workRemaining: &workRemaining
                )
            }
            if scratch.current.isEmpty {
                if position == scalarCount { break }
                position = compiled.hasWordAssertions ? position + 1 : scalarCount
                continue
            }
            scratch.next.removeAll(keepingCapacity: true)
            let nextGen = scratch.generation
            scratch.generation += 1
            let scalarValue: UInt32 = position < scalarCount ? scalars[position].value : 0
            threadLoop: for thread in scratch.current {
                if workRemaining <= 0 { break }
                switch program[thread.pc] {
                case .accept:
                    best = thread.slots
                    break threadLoop
                case let .character(predicate, continuation):
                    if position < scalarCount {
                        let matched = scalarValue < 128 ? predMasks[thread.pc].contains(UInt8(scalarValue)) : predicate.accepts(scalarValue)
                        if matched {
                            addThread(
                                Thread(pc: continuation, slots: thread.slots),
                                position: position + 1,
                                scalars: scalars,
                                program: program,
                                groupStartSlot: scratch.groupStartSlot,
                                into: &scratch.next,
                                stack: &scratch.stack,
                                visited: &scratch.visited,
                                generation: nextGen,
                                workRemaining: &workRemaining
                            )
                        }
                    }
                default:
                    break
                }
            }
            swap(&scratch.current, &scratch.next)
            if scratch.current.isEmpty && best != nil { break }
            position += 1
        }
        return workRemaining > 0 ? best : nil
    }

    private static func searchNext(
        scalars: [Unicode.Scalar],
        from origin: Int,
        compiled: Program,
        scratch: inout SearchScratch,
        workRemaining: inout Int
    ) -> CaptureSlots? {
        if !compiled.hasNullableRepetition {
            return searchNextStateMachine(scalars: scalars, from: origin, compiled: compiled, scratch: &scratch, workRemaining: &workRemaining)
        }
        let evaluation = ProgramEvaluation(scalars: scalars, program: compiled.instructions, groupStartSlot: scratch.groupStartSlot, workRemaining: workRemaining)
        var position = origin
        while position <= scalars.count && evaluation.workRemaining > 0 {
            if let outcome = evaluation.evaluate(compiled.start, position: position, active: []) {
                workRemaining = evaluation.workRemaining
                return outcome.slots
            }
            position += 1
        }
        workRemaining = evaluation.workRemaining
        return nil
    }

    private static func hasNullableRepetition(_ node: PatternNode) -> Bool {
        switch node {
        case .character, .assertion:
            return false
        case let .sequence(nodes), let .alternatives(nodes):
            return nodes.contains(where: hasNullableRepetition)
        case let .repeatNode(body, repetition):
            return (repetition != .optional && nullable(body)) || hasNullableRepetition(body)
        case let .group(_, body):
            return hasNullableRepetition(body)
        case let .counted(body, _, maximum):
            return (maximum == nil && nullable(body)) || hasNullableRepetition(body)
        }
    }

    private static func nullable(_ node: PatternNode) -> Bool {
        switch node {
        case .character:
            return false
        case .assertion:
            return true
        case let .sequence(nodes):
            return nodes.allSatisfy(nullable)
        case let .alternatives(nodes):
            return nodes.contains(where: nullable)
        case let .repeatNode(body, repetition):
            return repetition != .oneOrMore || nullable(body)
        case let .group(_, body):
            return nullable(body)
        case let .counted(body, minimum, maximum):
            return maximum == 0 || minimum == 0 || nullable(body)
        }
    }

    private static func compile(_ node: PatternNode, next: Int, program: inout [Instruction], captures: Bool) -> Int {
        let instruction: Instruction
        switch node {
        case let .character(predicate): instruction = .character(predicate, next)
        case let .assertion(test): instruction = .assertion(test, next)
        case let .sequence(nodes):
            return nodes.reversed().reduce(next) { compile($1, next: $0, program: &program, captures: captures) }
        case let .alternatives(nodes):
            guard let last = nodes.last else { return next }
            var tail = compile(last, next: next, program: &program, captures: captures)
            for node in nodes.dropLast().reversed() {
                let branch = compile(node, next: next, program: &program, captures: captures)
                program.append(.split(branch, tail))
                tail = program.count - 1
            }
            return tail
        case let .repeatNode(body, repetition):
            if repetition == .optional {
                let branch = compile(body, next: next, program: &program, captures: captures)
                instruction = .split(branch, next)
            } else {
                let loop = program.count
                program.append(.accept)
                let branch = compile(body, next: loop, program: &program, captures: captures)
                program[loop] = .loop(branch, next)
                guard repetition == .oneOrMore else { return loop }
                if nullable(body) {
                    program.append(.enterLoop(branch, loop))
                    return program.count - 1
                }
                return branch
            }
        case let .counted(body, minimum, maximum):
            var tail = next
            var required = minimum
            if let maximum {
                for _ in minimum..<maximum {
                    let branch = compile(body, next: tail, program: &program, captures: captures)
                    program.append(.split(branch, next))
                    tail = program.count - 1
                }
            } else {
                let loop = program.count
                program.append(.accept)
                let branch = compile(body, next: loop, program: &program, captures: captures)
                program[loop] = .loop(branch, next)
                if minimum == 0 {
                    tail = loop
                } else if nullable(body) {
                    program.append(.enterLoop(branch, loop))
                    tail = program.count - 1
                } else {
                    tail = branch
                }
                required = max(0, minimum - 1)
            }
            for _ in 0..<required {
                tail = compile(body, next: tail, program: &program, captures: captures)
            }
            return tail
        case let .group(index, body):
            if captures && index <= maxGroups {
                program.append(.save(index * 2 + 1, next))
                let endSave = program.count - 1
                let inner = compile(body, next: endSave, program: &program, captures: captures)
                program.append(.save(index * 2, inner))
                return program.count - 1
            }
            return compile(body, next: next, program: &program, captures: captures)
        }
        program.append(instruction)
        return program.count - 1
    }

    struct Pattern {
        private enum ClassAtom {
            case single(UInt32)
            case digit
            case word
            case space
            case category(Categories)

            func append(to ranges: inout [ClosedRange<UInt32>]) {
                switch self {
                case let .single(value): ranges.append(value...value)
                case .digit: ranges.append(48...57)
                case .word: ranges.append(contentsOf: [48...57, 65...90, 95...95, 97...122])
                case .space: ranges.append(contentsOf: [9...13, 32...32])
                case .category: break
                }
            }
        }

        let scalars: String.UnicodeScalarView
        var index: String.UnicodeScalarView.Index
        var groupCount = 0
        private let bytes: String.UTF8View
        private(set) var expandedBytes: Int

        init(_ pattern: String) {
            bytes = pattern.utf8
            expandedBytes = bytes.count
            scalars = pattern.unicodeScalars
            index = scalars.startIndex
        }

        var current: Unicode.Scalar? { index < scalars.endIndex ? scalars[index] : nil }

        private mutating func advance() {
            scalars.formIndex(after: &index)
        }

        mutating func expression(depth: Int = 0) -> PatternNode? {
            guard depth <= 16 else { return nil }
            var alternatives: [PatternNode] = []
            while true {
                var elements: [PatternNode] = []
                while let scalar = current, scalar != ")", scalar != "|" {
                    guard let node = atom(depth: depth) else { return nil }
                    elements.append(node)
                }
                alternatives.append(.sequence(elements))
                guard current == "|" else { break }
                advance()
            }
            return alternatives.count == 1 ? alternatives[0] : .alternatives(alternatives)
        }

        private mutating func countBound() -> Int? {
            let start = index
            var value = 0
            while let digit = current?.value, (48...57).contains(digit) {
                value = value * 10 + Int(digit - 48)
                guard value <= patternLimit else { return nil }
                advance()
            }
            return start == index ? nil : value
        }

        private mutating func counted(_ node: PatternNode, width: Int) -> PatternNode? {
            let brace = index
            advance()
            guard let minimum = countBound() else { return nil }
            let maximum: Int?
            if current == "," {
                advance()
                if current == "}" {
                    maximum = nil
                } else {
                    guard let upper = countBound(), upper >= minimum else { return nil }
                    maximum = upper
                }
            } else {
                maximum = minimum
            }
            guard current == "}" else { return nil }
            advance()
            let lowered: Int
            if let maximum {
                lowered = width * maximum + (maximum - minimum)
            } else {
                lowered = width * max(1, minimum) + 1
            }
            let original = width + bytes.distance(from: brace, to: index)
            expandedBytes += max(0, lowered - original)
            guard expandedBytes <= patternLimit else { return nil }
            return .counted(node, minimum: minimum, maximum: maximum)
        }

        mutating func atom(depth: Int) -> PatternNode? {
            let start = index
            let before = expandedBytes
            guard let scalar = current else { return nil }
            advance()
            let node: PatternNode
            switch scalar {
            case "^": return .assertion(.start)
            case "$": return .assertion(.end)
            case "(":
                groupCount += 1
                let g = groupCount
                guard let group = expression(depth: depth + 1), current == ")" else { return nil }
                advance()
                node = .group(g, group)
            case ".":
                node = .character(.anyExceptNewline)
            case "\\":
                if current == "b" || current == "B" {
                    let test: Assertion = current == "b" ? .boundary : .interior
                    advance()
                    return .assertion(test)
                }
                guard let pred = escapePredicate() else { return nil }
                node = .character(pred)
            case "[":
                let inverted = current == "^"
                if inverted { advance() }
                guard let pred = characterClass(inverted: inverted) else { return nil }
                node = .character(pred)
            case "]", "{", "}", "*", "+", "?":
                return nil
            default:
                node = .character(.scalar(scalar.value))
            }
            switch current {
            case "{":
                let width = bytes.distance(from: start, to: index) + (expandedBytes - before)
                return counted(node, width: width)
            case "?": advance(); return .repeatNode(node, .optional)
            case "*": advance(); return .repeatNode(node, .zeroOrMore)
            case "+": advance(); return .repeatNode(node, .oneOrMore)
            default: return node
            }
        }

        private mutating func characterClass(inverted: Bool) -> Predicate? {
            var ranges: [ClosedRange<UInt32>] = []
            var categories: Categories = []
            while let item = current, item != "]" {
                guard let start = classItem() else { return nil }
                if current == "-" {
                    let afterDash = scalars.index(after: index)
                    if afterDash < scalars.endIndex, scalars[afterDash] != "]" {
                        index = afterDash
                        guard case let .single(low) = start, let end = classItem(),
                              case let .single(high) = end, low <= high else { return nil }
                        ranges.append(low...high)
                        continue
                    }
                }
                if case let .category(category) = start { categories.formUnion(category) }
                start.append(to: &ranges)
            }
            guard current == "]", !ranges.isEmpty || !categories.isEmpty else { return nil }
            advance()
            if !categories.isEmpty { return .categories(categories, ranges, inverted: inverted) }
            if ranges.count == 1 {
                let only = ranges[0]
                if !inverted, only.lowerBound == only.upperBound {
                    return .scalar(only.lowerBound)
                }
                return .range(only.lowerBound, only.upperBound, inverted: inverted)
            }
            return .ranges(ranges, inverted: inverted)
        }

        private mutating func classItem() -> ClassAtom? {
            guard let scalar = current else { return nil }
            advance()
            return scalar == "\\" ? escapeAtom() : .single(scalar.value)
        }

        private mutating func escapePredicate() -> Predicate? {
            guard let scalar = current else { return nil }
            switch scalar {
            case "D": advance(); return .digit(inverted: true)
            case "W": advance(); return .word(inverted: true)
            case "S": advance(); return .space(inverted: true)
            case "P":
                advance()
                return category().map { .categories($0, [], inverted: true) }
            default:
                guard let atom = escapeAtom() else { return nil }
                switch atom {
                case let .single(value): return .scalar(value)
                case .digit: return .digit(inverted: false)
                case .word: return .word(inverted: false)
                case .space: return .space(inverted: false)
                case let .category(category): return .categories(category, [], inverted: false)
                }
            }
        }

        private mutating func category() -> Categories? {
            guard current == "{" else { return nil }
            advance()
            let category: Categories
            switch current {
            case "L": category = .letter
            case "M": category = .mark
            case "N": category = .number
            default: return nil
            }
            advance()
            guard current == "}" else { return nil }
            advance()
            return category
        }

        private mutating func escapeAtom() -> ClassAtom? {
            guard let scalar = current else { return nil }
            advance()
            switch scalar {
            case "d": return .digit
            case "w": return .word
            case "s": return .space
            case "n": return .single(10)
            case "r": return .single(13)
            case "t": return .single(9)
            case "p": return category().map { .category($0) }
            case "\\", ".", "[", "]", "(", ")", "{", "}", "|", "?", "*", "+", "^", "$", "-":
                return .single(scalar.value)
            default: return nil
            }
        }
    }
}
