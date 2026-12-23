import Foundation
import LoomCore

struct LoomAllowRule {
    enum Change: Equatable {
        case keep
        case wait
        case restore(String, replacing: NSRange, selection: NSRange)
    }

    var pattern = ""
    private var pending: (text: NSString, range: NSRange)?

    var isPending: Bool { pending != nil }

    mutating func willChange(_ text: String, in range: NSRange, marked: NSRange?) {
        guard !pattern.isEmpty else { return }
        if let pending, marked != nil || pending.range.length > 0 && range == NSRange(location: pending.range.location, length: 0) { return }
        var text = text
        text.makeContiguousUTF8()
        if let marked {
            pending = ((text as NSString).replacingCharacters(in: marked, with: "") as NSString, NSRange(location: marked.location, length: 0))
        } else {
            pending = (text as NSString, range)
        }
    }

    mutating func didChange(_ text: @autoclosure () -> String, isComposing: Bool) -> Change {
        guard let before = pending else { return .keep }
        guard !isComposing else { return .wait }
        pending = nil
        let after = text() as NSString
        let length = after.length - before.text.length + before.range.length
        guard length > 0 else { return .keep }
        let inserted = NSRange(location: before.range.location, length: length)
        if LoomTextFilter.allows(pattern, after.substring(with: inserted)) { return .keep }
        return .restore(before.text.substring(with: before.range), replacing: inserted, selection: before.range)
    }
}

enum LoomSingleLine {
    static func joined(_ text: String) -> String? {
        guard text.contains(where: \.isNewline) else { return nil }
        return text.split(whereSeparator: \.isNewline).joined(separator: " ")
    }
}

enum LoomFieldLines {
    static func count(filling height: CGFloat, lineHeight: CGFloat, limit: Int) -> Int {
        min(max(1, Int((height / max(1, lineHeight)).rounded())), max(1, limit))
    }
}
