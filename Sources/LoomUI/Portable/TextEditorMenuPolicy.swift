import Foundation

public enum TextEditorMenuPolicy {
    public static let maxSpellingGuesses = 8

    public struct ReplacementEdit: Equatable {
        public let range: NSRange
        public let replacementLength: Int

        public init(range: NSRange, replacementLength: Int) {
            self.range = range
            self.replacementLength = replacementLength
        }
    }

    public struct SelectionState: Equatable {
        public let range: NSRange
        public let updatesTypingAttributes: Bool
    }

    public static func allowsCommand(_ selectorName: String, isEditable: Bool, textLength: Int, isSpeaking: Bool) -> Bool? {
        switch selectorName {
        case "uppercaseWord:", "lowercaseWord:", "capitalizeWord:",
             "replaceQuotesInSelection:", "replaceDashesInSelection:", "replaceTextInSelection:":
            return isEditable && textLength > 0
        case "startSpeaking:":
            return textLength > 0
        case "stopSpeaking:":
            return isSpeaking
        case "orderFrontSubstitutionsPanel:", "lookUpInDictionary:":
            return true
        default:
            return nil
        }
    }

    public static func cappedGuesses<T>(_ guesses: [T]) -> [T] {
        Array(guesses.prefix(maxSpellingGuesses))
    }

    public static func isValidLookUpWord(_ text: String) -> Bool {
        text.rangeOfCharacter(from: .alphanumerics) != nil
    }

    public static func mappedRunRange(start: Int, prefixTransformedUTF16Count: Int) -> NSRange {
        NSRange(location: start, length: max(0, prefixTransformedUTF16Count - start))
    }

    public static func sortedReplacementIndices(ranges: [NSRange], inside target: NSRange) -> [Int] {
        ranges.indices
            .filter { NSIntersectionRange(ranges[$0], target).length == ranges[$0].length }
            .sorted { ranges[$0].location > ranges[$1].location }
    }

    public static func adjustedSelection(initial: NSRange, scope: NSRange, applied: [ReplacementEdit]) -> SelectionState {
        let hadSelection = initial.length > 0
        var end = NSMaxRange(scope)
        var caret = initial.location
        for edit in applied {
            let delta = edit.replacementLength - edit.range.length
            end += delta
            if NSMaxRange(edit.range) <= caret {
                caret += delta
            } else if edit.range.location < caret {
                caret = edit.range.location + edit.replacementLength
            }
        }
        let next = hadSelection
            ? NSRange(location: scope.location, length: max(0, end - scope.location))
            : NSRange(location: caret, length: 0)
        return SelectionState(range: next, updatesTypingAttributes: !hadSelection)
    }
}
