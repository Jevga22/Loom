import CLoomBridge
import Foundation
import LoomBridge

public final class LoomSpellingChecker {
    public var onChange: (() -> Void)?
    public private(set) var revision = 0
    package var answersAtOnce: Bool
    var heard: (@Sendable ([UInt16]) -> Void)?
    private let speller: LoomBridgeObject

    public init?(_ id: UInt64, inBackground: Bool = false) {
        guard let speller = try? LoomBridgeObject(LoomBridgeAnswer(id: id, length: 0, state: LOOM_BRIDGE_DONE)) else { return nil }
        (self.speller, answersAtOnce) = (speller, !inBackground)
    }

    public func ignore(_ word: String) { accept(word, keeps: false) }

    public func learn(_ word: String) { accept(word, keeps: true) }

    private func accept(_ word: String, keeps: Bool) {
        let letters = Array(word.utf16)
        heard?(letters)
        follow(speller.use { loom_spelling_accept($0, letters, letters.count, keeps) })
    }

    package func ask<Answer>(_ letters: @autoclosure () -> [UInt16], isPending: (Answer) -> Bool, _ call: (UInt64) -> Answer) -> Answer? {
        if let heard { heard(letters()) }
        return try? speller.use { id in
            var answer = call(id)
            while answersAtOnce, isPending(answer) {
                Thread.sleep(forTimeInterval: 0.001)
                answer = call(id)
            }
            return answer
        }
    }

    package func guesses(_ letters: @autoclosure () -> [UInt16], _ call: (UInt64) -> LoomBridgeAnswer) -> [String]? {
        let found = ask(letters(), isPending: { $0.first == 0 }) { (try? call($0).numbers()) ?? [] } ?? []
        guard found.first != 0 else { return nil }
        return String(decoding: found.dropFirst().map { UInt16(truncatingIfNeeded: $0) }, as: UTF16.self).split(separator: "\n", omittingEmptySubsequences: false).dropLast().map(String.init)
    }

    package func check(page: UInt64, focused: Bool, at offset: Int? = nil) -> LoomPageSpelling {
        heard?([])
        let result = speller.use { loom_page_spell(page, $0, revision, answersAtOnce, focused, offset != nil, offset ?? 0) }
        follow(result.revision)
        return result
    }

    package func follow(_ new: Int) {
        guard new > revision else { return }
        revision = new
        onChange?()
    }
}
