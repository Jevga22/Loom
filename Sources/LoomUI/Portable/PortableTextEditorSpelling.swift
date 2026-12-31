#if LOOM_PORTABLE
import CLoomBridge
import Foundation
import LoomBridge
import LoomNavigation
import LoomSpelling

extension LoomTypesetEditor {
    public static func checkSpellingAgain() { editors.live.forEach { $0.checkSpellingAgain() } }

    public func misspelling(at point: CGPoint, done: @escaping (LoomMisspelling?) -> Void) {
        guard checker != nil, let range = misspelledRange(at: index(at: point)) else { return done(nil) }
        answer(range, of: characters.substring(with: range), done)
    }

    private func answer(_ range: NSRange, of word: String, _ done: @escaping (LoomMisspelling?) -> Void) {
        guard TextEditorSpellingChoice(range: range, word: word, replacement: nil).applies(to: characters) else { return done(nil) }
        guard let found = guesses(for: range) else { return later { [weak self] in self?.answer(range, of: word, done) } }
        done(found.isEmpty ? nil : LoomMisspelling(range: range, word: word, guesses: Array(found.dropFirst().prefix(TextEditorMenuPolicy.maxSpellingGuesses))))
    }

    private func guesses(for range: NSRange, of token: UInt64 = 0) -> [String]? {
        guard let speller = checker else { return [] }
        lines.settle()
        return speller.guesses(Array(string.utf16)) { loom_editor_correction(lines.session, token, $0, selection.location, range.location, range.length) }
    }

    public func correct(_ misspelling: LoomMisspelling, with guess: String) {
        unmark()
        apply(TextEditorSpellingChoice(range: misspelling.range, word: misspelling.word, replacement: guess))
    }

    var checker: LoomSpellingChecker? { isSecret ? nil : Self.speller }

    func followSecrecy() {
        guard let view else { return }
        let secret = view.isInSecureTextField || sequence(first: view as LoomHostView, next: \.superview).contains { ($0 as? LoomView)?.accessibility.isSecure == true }
        guard secret != isSecret else { return }
        isSecret = secret
        if let id = lines.editor?.id { _ = loom_checking_record(id, true, false, .init(), 0, length) }
        if secret { checkText(in: NSRange(location: 0, length: length), skippingCaretWord: false) }
        checksAgain = true
        askSpellerAgain()
        refresh()
    }

    func checkSpellingAgain() {
        let all = NSRange(location: 0, length: length)
        guard composition == nil else {
            lines.hasFlags = loom_checking_record(lines.session, false, true, all.checking, 0, length)
            return
        }
        checkText(in: all, skippingCaretWord: lines.editor.map { loom_checking_mark($0.id, 0).hasSkipped } == true)
        refreshSelection()
        correctWord(typed: false)
    }

    private var canCorrect: Bool { isAutomaticSpellingCorrectionEnabled && isEditable && composition == nil && selection.length == 0 }

    func correctWord(typed: Bool) {
        guard canCorrect, checker != nil else { return }
        let place = askSpeller(isPending: \.pending) { loom_editor_completed_word(lines.session, selection.location, typed, $0) }
        waitForSpeller(place.pending)
        guard place.length > 0, let token = try? LoomBridgeObject(place.token) else { return }
        let range = NSRange(location: place.start, length: place.length)
        if checker?.answersAtOnce == true { correct(range, of: token) } else { later { [weak self] in self?.correct(range, of: token) } }
    }

    private func correct(_ range: NSRange, of token: LoomBridgeObject) {
        guard let found = token.use({ guesses(for: range, of: $0) }) else { return later { [weak self] in self?.correct(range, of: token) } }
        guard let guess = found.first, !guess.isEmpty, canCorrect else { return }
        let caret = selection.location, style = typingAttributes
        let correction = isAutomaticQuoteSubstitutionEnabled ? guess.replacingOccurrences(of: "'", with: "\u{2019}") : guess
        guard replace(range, keepingStyleIn: correction) else { return }
        let next = token.use { loom_typing_caret(caret, [range.location, range.length, correction.utf16.count], 1, length, lines.session, $0) }
        setSelection(NSRange(location: next, length: 0), user: false)
        typingAttributes = style
    }
}
#endif
