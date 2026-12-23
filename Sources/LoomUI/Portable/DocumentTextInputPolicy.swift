import Foundation

public enum LoomDocumentTextInputPolicy {
    public static let requiredActionNames: Set<String> = [
        "cut:", "paste:", "undo:", "redo:", "toggleBoldface:", "toggleItalics:", "toggleUnderline:"
    ]

    public static let optionalActionNames: Set<String> = [
        "delete:", "pasteAsPlainText:", "toggleContinuousSpellChecking:", "toggleGrammarChecking:", "toggleAutomaticSpellingCorrection:", "toggleAutomaticQuoteSubstitution:",
        "toggleAutomaticDashSubstitution:", "toggleAutomaticTextReplacement:", "checkSpelling:", "showGuessPanel:", "ignoreSpelling:", "changeSpelling:",
        "toggleSmartInsertDelete:", "toggleAutomaticLinkDetection:", "toggleAutomaticDataDetection:", "uppercaseWord:", "lowercaseWord:", "capitalizeWord:",
        "replaceQuotesInSelection:", "replaceDashesInSelection:", "replaceTextInSelection:", "orderFrontSubstitutionsPanel:", "startSpeaking:", "stopSpeaking:"
    ]

    public static func validationResult(_ validation: Bool?, allows: Bool?) -> Bool {
        validation ?? allows ?? true
    }
}
