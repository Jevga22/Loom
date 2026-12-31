import CLoomBridge
import Foundation

extension LoomTextEditor {
    public func checkTextNow() {
        if let id = lines.editor?.id { _ = loom_checking_record(id, true, false, .init(), 0, length) }
        checkText(in: NSRange(location: 0, length: length), skippingCaretWord: false)
        refresh()
    }

    public func spellingMark(at index: Int) -> SpellingMark? {
        guard lines.hasFlags, index >= 0, index < length else { return nil }
        return SpellingMark(rawValue: loom_checking_mark(lines.session, index).state)
    }

    func textCheckingSettingsChanged() {
        onTextCheckingSettingsChange?()
        checkTextNow()
    }

    func checkPendingText() {
        guard let id = lines.editor?.id else { return }
        let range = loom_checking_rechecks(id, true, composition != nil, .init())
        if range.location != NSNotFound { checkText(in: NSRange(range), skippingCaretWord: openGroup?.typing == true) }
    }

    func recheckSkippedWord() -> Bool {
        guard let id = lines.editor?.id else { return false }
        let skipped = loom_checking_rechecks(id, false, false, selection.checking)
        guard skipped.location != NSNotFound else { return false }
        checkText(in: NSRange(skipped), skippingCaretWord: false)
        return true
    }

    func classify(_ results: [LoomTextCheckingSession.CheckResult], spells: Bool, scope: NSRange, caret: Int? = nil, after selection: NSRange? = nil) -> LoomCheckingFlags {
        var rows = results.flatMap { result -> [Int] in
            switch result {
            case let .spelling(range): return [LoomTextCheckingSession.Mark.spelling.rawValue, 0, range.location, range.length]
            case let .grammar(outer, details): return details.flatMap { [LoomTextCheckingSession.Mark.grammar.rawValue, outer.location, $0.location, $0.length] }
            }
        }
        let ask = { [self] in loom_checking_classify(lines.session, scope.checking, $0, &rows, rows.count / 4, caret != nil, caret ?? 0, length, selection?.checking ?? .init(location: -1, length: 0)) }
        let found = spells ? askSpeller(isPending: \.pending, ask) : ask(0)
        waitForSpeller(found.pending)
        return found
    }

    func checkText(in proposed: NSRange, skippingCaretWord: Bool) {
        let enabled = isContinuousSpellCheckingEnabled || isGrammarCheckingEnabled
        guard enabled || lines.hasFlags else { return }
        let paragraphs = characters.paragraphRange(for: clamp(proposed))
        guard paragraphs.length > 0 else { return }
        let caret = skippingCaretWord && selection.length == 0 ? selection.location : nil
        let results = enabled ? checkingResults(in: paragraphs, spelling: isContinuousSpellCheckingEnabled, grammar: isGrammarCheckingEnabled, typingAt: caret) : []
        lines.hasFlags = classify(results, spells: isContinuousSpellCheckingEnabled, scope: paragraphs, caret: caret).marked
    }

    static func planSubstitutions(_ candidates: [LoomTextCheckingSession.SubstitutionCandidate], caret: Int, typedLength: Int) -> [LoomTextCheckingSession.SubstitutionCandidate] {
        let rows = candidates.flatMap { [$0.kind.rawValue, $0.range.location, $0.range.length] }
        var order = [Int](repeating: 0, count: candidates.count)
        let count = loom_typing_plan(rows, candidates.count, caret, typedLength, &order)
        return order.prefix(count).map { candidates[$0] }
    }

    func substituteAfterTyping(_ typed: String) {
        guard composition == nil, selection.length == 0 else { return }
        defer { correctTypedWord(after: typed) }
        guard let last = typed.unicodeScalars.last,
              isAutomaticQuoteSubstitutionEnabled || isAutomaticDashSubstitutionEnabled || isAutomaticSpellingCorrectionEnabled || isAutomaticTextReplacementEnabled else { return }
        lines.settle()
        let caret = selection.location
        let request = loom_typing_kinds(lines.session, caret, typed == "\"" || typed == "'",
            CharacterSet.whitespacesAndNewlines.union(.punctuationCharacters).contains(last),
            isAutomaticQuoteSubstitutionEnabled, isAutomaticDashSubstitutionEnabled, isAutomaticSpellingCorrectionEnabled, isAutomaticTextReplacementEnabled)
        let kinds = LoomTextCheckingSession.SubstitutionKinds(rawValue: Int(request.kinds))
        guard !kinds.isEmpty, request.range.length > 0 else { return }
        let planned = Self.planSubstitutions(substitutions(kinds, in: NSRange(request.range)), caret: caret, typedLength: (typed as NSString).length)
        guard !planned.isEmpty else { return }
        let applied = planned.compactMap { replace($0.range, keepingStyleIn: $0.replacement) ? [$0.range.location, $0.range.length, ($0.replacement as NSString).length] : nil }
        let next = loom_typing_caret(caret, applied.flatMap { $0 }, applied.count, length, 0, 0)
        setSelection(NSRange(location: next, length: 0), user: false)
    }

    func misspelledRange(at index: Int) -> NSRange? {
        guard lines.hasFlags else { return nil }
        let found = loom_checking_mark(lines.session, index).spelling
        return found.length > 0 ? NSRange(location: found.location, length: found.length) : nil
    }

    static func setting(_ toggle: LoomEditorChecking) -> ReferenceWritableKeyPath<LoomTextEditor, Bool>? {
        switch toggle {
        case LOOM_CHECK_SPELLING: return \.isContinuousSpellCheckingEnabled
        case LOOM_CHECK_GRAMMAR: return \.isGrammarCheckingEnabled
        case LOOM_CHECK_CORRECTION: return \.isAutomaticSpellingCorrectionEnabled
        case LOOM_CHECK_QUOTES: return \.isAutomaticQuoteSubstitutionEnabled
        case LOOM_CHECK_DASHES: return \.isAutomaticDashSubstitutionEnabled
        case LOOM_CHECK_REPLACEMENT: return \.isAutomaticTextReplacementEnabled
        case LOOM_CHECK_SMART: return \.smartInsertDeleteEnabled
        case LOOM_CHECK_LINKS: return \.isAutomaticLinkDetectionEnabled
        case LOOM_CHECK_DETECTORS: return \.isAutomaticDataDetectionEnabled
        default: return nil
        }
    }

    func performTextAction(_ name: String) -> Bool? {
        if let change = TextEditorCaseChange(rawValue: name) { return changeCase(change) }
        let checking = command(name).checking
        if let key = Self.setting(checking) {
            self[keyPath: key].toggle()
            return true
        }
        if checking == LOOM_CHECK_NEXT { return selectNextMisspelling() }
        switch name {
        case "replaceQuotesInSelection:": return replaceInSelection(.quote)
        case "replaceDashesInSelection:": return replaceInSelection(.dash)
        case "replaceTextInSelection:": return replaceInSelection(.replacement)
        default: return nil
        }
    }

    func apply(_ guess: TextEditorSpellingChoice) {
        guard let replacement = guess.replacement, guess.applies(to: characters) else { return }
        _ = replace(guess.range, keepingStyleIn: replacement)
    }

    func selectNextMisspelling() -> Bool {
        guard length > 0 else { return false }
        let whole = NSRange(location: 0, length: length)
        let results = checkingResults(in: whole, spelling: true, grammar: false, typingAt: nil)
        let next = classify(results, spells: true, scope: whole, after: selection).next
        guard next.length > 0 else {
            showMisspelling("")
            return false
        }
        let range = NSRange(next)
        select(range)
        showMisspelling(characters.substring(with: range))
        return true
    }

    func menu(at point: CGPoint?, guesses: (NSRange) -> [String], lookUpTitle: (String) -> String) -> TextEditorMenu {
        let text = characters
        var menu = TextEditorMenu()
        menu.noGuesses = textCheckingMenuTitles.noGuesses
        menu.ignoreSpelling = textCheckingMenuTitles.ignoreSpelling
        menu.learnSpelling = textCheckingMenuTitles.learnSpelling
        menu.misspelling = point.flatMap { misspelledRange(at: index(at: $0)) }.map {
            .init(range: $0, word: text.substring(with: $0), guesses: guesses($0))
        }
        menu.lookUp = lookUpRange(at: point).map {
            let word = text.substring(with: $0)
            return .init(range: $0, word: word, title: lookUpTitle(word))
        }
        return menu
    }

    private func lookUpRange(at point: CGPoint?) -> NSRange? {
        if selection.length > 0 { return selection }
        guard let point, length > 0 else { return nil }
        let word = wordRange(at: hit(point).character)
        guard word.length > 0 else { return nil }
        return characters.substring(with: word).unicodeScalars.contains { $0.properties.isAlphabetic || $0.properties.numericType != nil } ? word : nil
    }

    private func changeCase(_ change: TextEditorCaseChange) -> Bool {
        guard isEditable else { return false }
        unmark()
        let range = selection.length > 0 ? selection : wordRange(at: head)
        guard range.length > 0 else { return false }
        let original = lines.text.attributedSubstring(from: range)
        let result = change.apply(to: original)
        guard result.string != original.string else { return true }
        guard edit(.other, replacing: range, with: result, checks: true) else { return false }
        setSelection(NSRange(location: range.location, length: result.length), user: false)
        return true
    }

    private func replaceInSelection(_ kind: LoomTextCheckingSession.SubstitutionKinds) -> Bool {
        guard isEditable, length > 0 else { return false }
        unmark()
        let initialSelection = selection
        let range = initialSelection.length > 0 ? initialSelection : NSRange(location: 0, length: length)
        let matches = substitutions(kind, in: range)
        var order = [UInt32](repeating: 0, count: matches.count)
        let count = loom_editor_replacement_order(matches.flatMap { [$0.range.location, $0.range.length] }, matches.count, range.location, range.length, &order)
        guard count > 0 else { return true }
        var edits: [Int] = []
        let changed = editAsOneStep {
            for match in order.prefix(count).map({ matches[Int($0)] }) where replace(match.range, keepingStyleIn: match.replacement) {
                edits += [match.range.location, match.range.length, (match.replacement as NSString).length]
            }
            return !edits.isEmpty
        }
        if changed {
            let next = loom_editor_selection(initialSelection.location, initialSelection.length, range.location, range.length, edits, edits.count / 3)
            setSelection(NSRange(location: next.start, length: next.end - next.start), user: false)
            if next.updateTyping { updateTypingAttributes() }
        }
        return true
    }
}
