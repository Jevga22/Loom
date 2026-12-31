#if LOOM_PORTABLE
import CLoomBridge
import Foundation
import LoomBridge
import LoomNavigation
import LoomSpelling

extension LoomTypesetEditor {
    public static func checkSpellingAgain() { editors.live.forEach { $0.checkSpellingAgain() } }

    public func misspelling(at point: CGPoint, done: @escaping (LoomMisspelling?) -> Void) {
        guard let speller = checker, let range = misspelledRange(at: index(at: point)) else { return done(nil) }
        let word = characters.substring(with: range), isWanted = isStillWanted
        speller.suggestions(for: word, limit: TextEditorMenuPolicy.maxSpellingGuesses, isWanted: isWanted) { done(isWanted() ? LoomMisspelling(range: range, word: word, guesses: $0) : nil) }
    }

    public func correct(_ misspelling: LoomMisspelling, with guess: String) {
        unmark()
        apply(TextEditorSpellingChoice(range: misspelling.range, word: misspelling.word, replacement: guess))
    }

    func misspellings(in range: NSRange, typingAt caret: Int?) -> [NSRange] {
        guard let speller = checker else { return [] }
        let letters = Array(characters.substring(with: range).utf16)
        let found = speller.check(letters, in: 0 ..< letters.count, typingAt: caret.map { $0 - range.location }, isWanted: isStillWanted)
        let wrong = found.misspellings + (found.typed.map { [$0] } ?? [])
        return wrong.map { NSRange(location: range.location + $0.lowerBound, length: $0.count) }
    }

    private var checker: LoomSpellingChecker? { isSecret ? nil : Self.speller }

    private var isStillWanted: @Sendable () -> Bool { { [requests] in !requests.isCancelled } }

    func followSecrecy() {
        guard let view else { return }
        let secret = view.isInSecureTextField || sequence(first: view as LoomHostView, next: \.superview).contains { ($0 as? LoomView)?.accessibility.isSecure == true }
        guard secret != isSecret else { return }
        isSecret = secret
        requests.cancel()
        requests = DispatchWorkItem {}
        if let id = lines.editor?.id { _ = loom_checking_record(id, true, false, .init(), 0, length) }
        if secret { checkText(in: NSRange(location: 0, length: length), skippingCaretWord: false) } else { checkSpellingAgain() }
        refresh()
    }

    private func checkSpellingAgain() {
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
        guard canCorrect, let speller = checker else { return }
        lines.settle()
        let place = loom_editor_completed_word(lines.session, selection.location, typed)
        guard place.length > 0, let token = try? LoomBridgeObject(place.token) else { return }
        let end = place.length - 1, isWanted = isStillWanted
        guard let wrong = speller.check([], in: end ..< end, place: token, isWanted: isWanted).misspellings.last, canCorrect else { return }
        let range = NSRange(location: place.start + wrong.lowerBound, length: wrong.count)
        lines.settle()
        guard token.use({ loom_editor_correction(lines.session, $0, selection.location, range.location, range.length) }) else { return }
        speller.correction(at: token, isWanted: isWanted) { [weak self] guess in
            guard isWanted(), let self, let guess, self.canCorrect else { return }
            self.lines.settle()
            let caret = self.selection.location, style = self.typingAttributes
            guard token.use({ loom_editor_correction(self.lines.session, $0, caret, range.location, range.length) }) else { return }
            let correction = self.isAutomaticQuoteSubstitutionEnabled ? guess.replacingOccurrences(of: "'", with: "\u{2019}") : guess
            guard self.replace(range, keepingStyleIn: correction) else { return }
            let next = token.use { loom_typing_caret(caret, [range.location, range.length, correction.utf16.count], 1, self.length, self.lines.session, $0) }
            self.setSelection(NSRange(location: next, length: 0), user: false)
            self.typingAttributes = style
        }
    }
}
#endif
