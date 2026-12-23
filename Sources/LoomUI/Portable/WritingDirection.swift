import Foundation

public enum LoomWritingDirection {
    private static let isolateInitiators = CharacterSet(charactersIn: "\u{2066}\u{2067}\u{2068}")
    private static let strongRightToLeftCharacter = "\u{05D0}"
    private static let initialPrefixLength = 64

    static func resolvesRightToLeft(_ paragraph: String, trailingSpaceIsRightToLeft: (String) -> Bool) -> Bool {
        let text = paragraph as NSString
        guard text.length > 0 else { return false }
        if text.rangeOfCharacter(from: isolateInitiators).location == NSNotFound {
            var prefixLength = initialPrefixLength
            while prefixLength < text.length {
                let prefix = text.substring(with: text.rangeOfComposedCharacterSequences(for: NSRange(location: 0, length: prefixLength)))
                if trailingSpaceIsRightToLeft(prefix) { return true }
                if !trailingSpaceIsRightToLeft(prefix + strongRightToLeftCharacter) { return false }
                prefixLength *= 2
            }
        }
        return trailingSpaceIsRightToLeft(paragraph)
    }

    static func paragraphContents(_ text: NSString, at index: Int) -> NSRange? {
        guard index >= 0, index <= text.length, text.length > 0 else { return nil }
        var start = 0, end = 0, contentsEnd = 0
        text.getParagraphStart(&start, end: &end, contentsEnd: &contentsEnd, for: NSRange(location: index, length: 0))
        return end > start ? NSRange(location: start, length: contentsEnd - start) : nil
    }

    static func edge(of selection: NSRange, right: Bool, rightToLeft: Bool) -> Int {
        right != rightToLeft ? NSMaxRange(selection) : selection.location
    }
}

struct LoomEmptyLine {
    enum Edge { case left, right, center }

    var edge: Edge
    var indent: CGFloat
    var padding: CGFloat
    var width: CGFloat

    func caretX(caretWidth: CGFloat) -> CGFloat {
        switch edge {
        case .left: return indent + padding
        case .right: return max(padding, width - padding - caretWidth)
        case .center: return max(padding, (width - caretWidth) / 2)
        }
    }
}
