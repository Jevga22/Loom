import AppKit

extension LoomTextKitEditor {
    static let stockMenuTitles: [String: String] = {
        var titles: [String: String] = [:]
        func collect(_ menu: NSMenu) {
            for item in menu.items {
                if let submenu = item.submenu {
                    if let first = submenu.items.first(where: { $0.action != nil }), let action = first.action {
                        titles["menu:" + NSStringFromSelector(action)] = item.title
                    }
                    collect(submenu)
                } else if let action = item.action {
                    titles[NSStringFromSelector(action)] = titles[NSStringFromSelector(action)] ?? item.title
                }
            }
        }
        if let menu = NSTextView.defaultMenu { collect(menu) }
        return titles
    }()

    static let appKitBundle = Bundle(identifier: "com.apple.AppKit")
    static var speech: NSSpeechSynthesizer?

    @objc func lookUpInDictionary(_ sender: Any?) {
        _ = lookUp(sender)
    }

    static func stockTitle(_ key: String, _ fallback: String) -> String {
        stockMenuTitles[key] ?? fallback
    }

    static func lookUpTitle(_ word: String) -> String {
        let format = appKitBundle?.localizedString(forKey: "Look Up \u{201C}%@\u{201D}", value: "Look Up \u{201C}%@\u{201D}", table: "MenuCommands") ?? "Look Up \u{201C}%@\u{201D}"
        return String(format: format, word)
    }

    public func standardMenu(for event: NSEvent?) -> NSMenu {
        let menu = NSMenu()
        let point = event.flatMap { event in view.map { $0.convert(event.locationInWindow, from: nil) } }
        if let point { addSpellingGuesses(to: menu, at: index(at: point)) }
        if let lookUp = lookUpRange(at: point) {
            let word = (textStorage.string as NSString).substring(with: lookUp)
            menu.addItem(standardItem(Self.lookUpTitle(word), "lookUpInDictionary:", nil, choice: SpellingChoice(range: lookUp, word: word, replacement: nil)))
            menu.addItem(.separator())
        }
        menu.addItem(standardItem("Cut", "cut:", nil))
        menu.addItem(standardItem("Copy", "copy:", nil))
        menu.addItem(standardItem("Paste", "paste:", nil))
        menu.addItem(standardItem("Paste and Match Style", "pasteAsPlainText:", nil))
        menu.addItem(.separator())
        if #available(macOS 13.0, *), selection.length > 0 {
            let share = NSSharingServicePicker(items: [plainString(in: selection)]).standardShareMenuItem
            menu.addItem(share)
            menu.addItem(.separator())
        }
        menu.addItem(standardSubmenu("Spelling and Grammar", "showGuessPanel:", [
            ("Show Spelling and Grammar", "showGuessPanel:"), ("Check Document Now", "checkSpelling:"), nil,
            ("Check Spelling While Typing", "toggleContinuousSpellChecking:"), ("Check Grammar With Spelling", "toggleGrammarChecking:"),
            ("Correct Spelling Automatically", "toggleAutomaticSpellingCorrection:"),
        ]))
        menu.addItem(standardSubmenu("Substitutions", "replaceQuotesInSelection:", [
            ("Replace Quotes", "replaceQuotesInSelection:"), ("Replace Dashes", "replaceDashesInSelection:"), ("Replace Text", "replaceTextInSelection:"), nil,
            ("Show Substitutions", "orderFrontSubstitutionsPanel:"), nil,
            ("Smart Copy/Paste", "toggleSmartInsertDelete:"), ("Smart Quotes", "toggleAutomaticQuoteSubstitution:"), ("Smart Dashes", "toggleAutomaticDashSubstitution:"),
            ("Smart Links", "toggleAutomaticLinkDetection:"), ("Data Detectors", "toggleAutomaticDataDetection:"), ("Text Replacement", "toggleAutomaticTextReplacement:"),
        ]))
        menu.addItem(standardSubmenu("Transformations", "uppercaseWord:", [
            ("Make Upper Case", "uppercaseWord:"), ("Make Lower Case", "lowercaseWord:"), ("Capitalize", "capitalizeWord:"),
        ]))
        menu.addItem(standardSubmenu("Speech", "startSpeaking:", [("Start Speaking", "startSpeaking:"), ("Stop Speaking", "stopSpeaking:")]))
        return menu
    }

    func addSpellingGuesses(to menu: NSMenu, at index: Int) {
        guard let range = misspelledRange(at: index) else { return }
        let word = (textStorage.string as NSString).substring(with: range)
        let guesses = spellingGuesses(textStorage.string, range, documentTag)
        if guesses.isEmpty {
            let none = NSMenuItem(title: textCheckingMenuTitles.noGuesses, action: nil, keyEquivalent: "")
            none.isEnabled = false
            menu.addItem(none)
        }
        for guess in TextEditorMenuPolicy.cappedGuesses(guesses) {
            menu.addItem(standardItem(guess, "applySpellingGuess:", nil, choice: SpellingChoice(range: range, word: word, replacement: guess)))
        }
        menu.addItem(.separator())
        menu.addItem(standardItem(textCheckingMenuTitles.ignoreSpelling, "ignoreSpelling:", nil, choice: SpellingChoice(range: range, word: word, replacement: nil)))
        menu.addItem(standardItem(textCheckingMenuTitles.learnSpelling, "learnSpelling:", nil, choice: SpellingChoice(range: range, word: word, replacement: nil)))
        menu.addItem(.separator())
    }

    func lookUpRange(at point: CGPoint?) -> NSRange? {
        if selection.length > 0 { return selection }
        guard let point, textStorage.length > 0 else { return nil }
        let word = wordRange(at: characterIndex(at: point))
        guard word.length > 0 else { return nil }
        let text = (textStorage.string as NSString).substring(with: word)
        return TextEditorMenuPolicy.isValidLookUpWord(text) ? word : nil
    }

    func standardItem(_ fallback: String, _ action: String, _ keyEquivalent: String?, choice: SpellingChoice? = nil) -> NSMenuItem {
        let title = choice == nil ? Self.stockTitle(action, fallback) : fallback
        let item = NSMenuItem(title: title, action: NSSelectorFromString(action), keyEquivalent: keyEquivalent ?? "")
        if let choice {
            item.target = self
            item.representedObject = choice
        }
        if let state = toggleState(NSSelectorFromString(action)) { item.state = state ? .on : .off }
        return item
    }

    func standardSubmenu(_ fallback: String, _ firstAction: String, _ entries: [(String, String)?]) -> NSMenuItem {
        let title = Self.stockTitle("menu:" + firstAction, fallback)
        let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        let submenu = NSMenu(title: title)
        for entry in entries {
            submenu.addItem(entry.map { standardItem($0.0, $0.1, nil) } ?? .separator())
        }
        item.submenu = submenu
        return item
    }

    func allowsStandardMenuCommand(_ action: Selector) -> Bool? {
        TextEditorMenuPolicy.allowsCommand(
            NSStringFromSelector(action),
            isEditable: isEditable,
            textLength: textStorage.length,
            isSpeaking: LoomTextKitEditor.speech?.isSpeaking == true
        )
    }

    func performStandardMenuCommand(_ name: String, sender: Any?) -> Bool {
        switch name {
        case "uppercaseWord:": return transformWords { $0.uppercased() }
        case "lowercaseWord:": return transformWords { $0.lowercased() }
        case "capitalizeWord:": return transformWords { $0.capitalized }
        case "replaceQuotesInSelection:": return replaceInSelection(NSTextCheckingResult.CheckingType.quote.rawValue)
        case "replaceDashesInSelection:": return replaceInSelection(NSTextCheckingResult.CheckingType.dash.rawValue)
        case "replaceTextInSelection:": return replaceInSelection(NSTextCheckingResult.CheckingType.replacement.rawValue)
        case "orderFrontSubstitutionsPanel:": NSSpellChecker.shared.substitutionsPanel.orderFront(sender)
        case "startSpeaking:":
            guard textStorage.length > 0 else { return false }
            let text = selection.length > 0 ? plainString(in: selection) : textStorage.string
            let speech = LoomTextKitEditor.speech ?? NSSpeechSynthesizer()
            LoomTextKitEditor.speech = speech
            return speech.startSpeaking(text)
        case "stopSpeaking:": LoomTextKitEditor.speech?.stopSpeaking()
        case "lookUpInDictionary:": return lookUp(sender)
        default: return false
        }
        return true
    }

    func transformWords(_ transform: (String) -> String) -> Bool {
        guard isEditable else { return false }
        unmark()
        let range = selection.length > 0 ? selection : wordRange(at: head)
        guard range.length > 0 else { return false }
        let original = textStorage.attributedSubstring(from: range)
        let transformed = transform(original.string)
        let result = NSMutableAttributedString(string: transformed)
        var start = 0
        original.enumerateAttributes(in: NSRange(location: 0, length: original.length), options: []) { attributes, run, _ in
            let end = transform((original.string as NSString).substring(to: NSMaxRange(run))).utf16.count
            let mapped = TextEditorMenuPolicy.mappedRunRange(start: start, prefixTransformedUTF16Count: end)
            result.setAttributes(attributes, range: mapped)
            start = end
        }
        guard result.string != original.string else { return true }
        guard edit(.other, replacing: range, with: result, checks: true) else { return false }
        setSelection(NSRange(location: range.location, length: result.length), user: false)
        return true
    }

    func replaceInSelection(_ types: NSTextCheckingTypes) -> Bool {
        guard isEditable, textStorage.length > 0 else { return false }
        unmark()
        let initialSelection = selection
        let range = initialSelection.length > 0 ? initialSelection : NSRange(location: 0, length: textStorage.length)
        let matches = textChecker(textStorage.string, range, types, documentTag)
        let order = TextEditorMenuPolicy.sortedReplacementIndices(ranges: matches.map(\.range), inside: range)
        let results = order.compactMap { index -> (NSRange, String)? in
            let result = matches[index]
            guard let replacement = result.replacementString else { return nil }
            return (result.range, replacement)
        }
        guard !results.isEmpty else { return true }
        var appliedEdits: [TextEditorMenuPolicy.ReplacementEdit] = []
        let applied = editAsOneStep {
            var changed = false
            for (target, replacement) in results {
                let attributes = textStorage.attributes(at: target.location, effectiveRange: nil)
                if edit(.other, replacing: target, with: NSAttributedString(string: replacement, attributes: attributes), checks: true) {
                    appliedEdits.append(.init(range: target, replacementLength: (replacement as NSString).length))
                    changed = true
                }
            }
            return changed
        }
        if applied {
            let next = TextEditorMenuPolicy.adjustedSelection(initial: initialSelection, scope: range, applied: appliedEdits)
            setSelection(next.range, user: false)
            if next.updatesTypingAttributes { updateTypingAttributes() }
        }
        return true
    }

    func lookUp(_ sender: Any?) -> Bool {
        guard let view else { return false }
        let range = ((sender as? NSMenuItem)?.representedObject as? SpellingChoice)?.range ?? (selection.length > 0 ? selection : wordRange(at: head))
        guard range.length > 0, NSMaxRange(range) <= textStorage.length else { return false }
        layoutManager.ensureLayout(for: textContainer)
        let glyph = layoutManager.glyphIndexForCharacter(at: range.location)
        let line = layoutManager.lineFragmentRect(forGlyphAt: glyph, effectiveRange: nil)
        let location = layoutManager.location(forGlyphAt: glyph)
        let baseline = CGPoint(x: line.minX + location.x + textInset.width, y: line.minY + location.y + textOriginY)
        view.showDefinition(for: textStorage.attributedSubstring(from: range), at: baseline)
        return true
    }
}
