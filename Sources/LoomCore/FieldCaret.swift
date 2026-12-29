import CLoomBridge
import Foundation

public enum LoomFieldCaret {
    package static func wordDeletionEdge(in text: NSString, from caret: Int, to edge: Int) -> Int {
        var start = 0, end = 0, contents = 0
        text.getLineStart(&start, end: &end, contentsEnd: &contents, for: NSRange(location: edge > caret ? caret : caret - 1, length: 0))
        if edge > caret { return caret >= contents ? end : min(contents, edge) }
        return caret > contents ? contents : max(start, edge)
    }

    package static func paragraphStep(in text: NSString, from caret: Int, forward: Bool) -> Int {
        let at = forward ? caret : max(0, caret - 1)
        let paragraph = text.paragraphRange(for: NSRange(location: at, length: 0))
        return forward ? NSMaxRange(paragraph) : paragraph.location
    }

    public static func location(after text: String, replacing previous: String, caret: Range<Int>) -> Int {
        loom_field_location(Array(text.utf8), text.utf8.count, Array(previous.utf8), previous.utf8.count, caret.lowerBound, caret.upperBound)
    }
}
