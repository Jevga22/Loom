struct SpellingSimilarity {
    private static let mostRoots = 80
    private static let mostForms = 6_000
    private static let effort = 3_000_000
    static let longest = 48

    private let rules: SpellingRules
    private let words: SpellingWords
    private let flags: SpellingFlagTable
    private let wanted: [UInt16]

    init(_ dictionary: LoomSpellingDictionary, _ wanted: [UInt16]) { (rules, words, flags, self.wanted) = (dictionary.rules, dictionary.words, dictionary.flags, wanted) }

    func nearest(_ limit: Int, unlike: Set<[UInt16]>) -> [[UInt16]] {
        let reach = min(4, max(1, (wanted.count + 1) / 3))
        var best: [(word: [UInt16], cost: Int)] = [], seen = unlike, left = Self.mostForms, work = Self.effort
        func fits(_ length: Int) -> Bool { abs(length - wanted.count) <= reach }
        func offer(_ word: [UInt16]) {
            left -= 1
            guard fits(word.count), let cost = distance(word, within: reach * 5), seen.insert(word).inserted else { return }
            let place = best.firstIndex { $0.cost > cost } ?? best.count
            guard place < limit else { return }
            best.insert((word, cost), at: place)
            if best.count > limit { best.removeLast() }
        }
        for root in roots() {
            let word = Array(words[root])
            offer(word)
            for flag in flags.flags(words.flags(root)) {
                for index in rules.suffixes.byFlag[flag] ?? [] {
                    work -= 1
                    guard left > 0, work > 0 else { break }
                    let affix = rules.suffixes.affixes[index]
                    guard fits(word.count - affix.strip.count + affix.add.count), let form = rules.suffixes.added(index, atEndOf: word) else { continue }
                    offer(form)
                }
                for index in rules.prefixes.byFlag[flag] ?? [] {
                    work -= 1
                    guard left > 0, work > 0 else { break }
                    let affix = rules.prefixes.affixes[index]
                    guard fits(word.count - affix.strip.count + affix.add.count), let form = rules.prefixes.added(index, atStartOf: word) else { continue }
                    offer(form)
                }
            }
            if left <= 0 || work <= 0 { break }
        }
        return best.map(\.word)
    }

    private func roots() -> [Int] {
        var pairs = Set<UInt32>(), mask: UInt64 = 0
        for (index, letter) in wanted.enumerated() {
            mask |= 1 << UInt64(letter & 63)
            if index > 0 { pairs.insert(UInt32(wanted[index - 1]) << 16 | UInt32(letter)) }
        }
        var ranked: [(word: Int, score: Int)] = [], floor = 0
        for index in 0 ..< words.count {
            let word = words[index]
            guard word.count <= wanted.count + 3, word.count + 8 >= wanted.count, !flags.contains(words.flags(index), SpellingFlagSets.hidden) else { continue }
            var other: UInt64 = 0
            for letter in word { other |= 1 << UInt64(rules.letters.lower(letter) & 63) }
            guard (other & ~mask).nonzeroBitCount <= 2 else { continue }
            var score = 0, last: UInt16 = 0, same = true
            for (offset, raw) in word.enumerated() {
                let letter = rules.letters.lower(raw)
                if offset > 0, pairs.contains(UInt32(last) << 16 | UInt32(letter)) { score += 3 }
                if same, offset < wanted.count, wanted[offset] == letter { score += 1 } else { same = false }
                last = letter
            }
            score = score * 4 - abs(word.count - wanted.count) * 2 - max(0, word.count - wanted.count) * 2
            guard score > floor else { continue }
            ranked.append((index, score))
            if ranked.count >= Self.mostRoots * 4 {
                ranked.sort { $0.score == $1.score ? $0.word < $1.word : $0.score > $1.score }
                ranked.removeLast(ranked.count - Self.mostRoots)
                floor = ranked.last?.score ?? 0
            }
        }
        return ranked.sorted { $0.score == $1.score ? $0.word < $1.word : $0.score > $1.score }.prefix(Self.mostRoots).map(\.word)
    }

    private func distance(_ raw: [UInt16], within limit: Int) -> Int? {
        let word = rules.letters.lower(raw)
        var before = [Int](), row = Array(stride(from: 0, through: word.count * 4, by: 4))
        for (i, letter) in wanted.enumerated() {
            var next = [(i + 1) * 4], least = next[0]
            for (j, other) in word.enumerated() {
                var cost = min(row[j] + (letter == other ? 0 : 5), row[j + 1] + 4, next[j] + 4)
                if i > 0, j > 0, letter == word[j - 1], wanted[i - 1] == other { cost = min(cost, before[j - 1] + 4) }
                next.append(cost)
                least = min(least, cost)
            }
            guard least <= limit + 5 else { return nil }
            (before, row) = (row, next)
        }
        guard let cost = row.last, cost <= limit else { return nil }
        return cost * 2 + (word.first == wanted.first ? 0 : 3)
    }
}
