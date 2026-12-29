import CLoomBridge
import LoomBridge
import Foundation

public enum LoomShownTextSelection {
    private static func range(_ text: String, _ offset: Int, utf16: Bool, paragraph: Bool) -> Range<Int>? {
        let r = loom_shown_range(Array(text.utf8), text.utf8.count, offset, utf16, paragraph)
        return r.start < 0 ? nil : r.start..<r.end
    }

    private static func copied(_ text: String, _ range: Range<Int>, utf16: Bool) -> String? {
        let answer = loom_shown_copy(Array(text.utf8), text.utf8.count, range.lowerBound, range.upperBound, utf16)
        return (try? answer.bytes()).map { String(decoding: $0, as: UTF8.self) }
    }

    public static func word(in string: NSString, atUTF16 offset: Int) -> NSRange? {
        return range(string as String, offset, utf16: true, paragraph: false).map { NSRange($0) }
    }

    public static func word(in text: String, atUTF8 offset: Int) -> Range<Int> {
        range(text, offset, utf16: false, paragraph: false) ?? 0..<0
    }

    public static func paragraph(in text: String, atUTF16 offset: Int) -> NSRange {
        NSRange(range(text, offset, utf16: true, paragraph: true) ?? 0..<0)
    }

    public static func paragraph(in text: String, atUTF8 offset: Int) -> Range<Int> {
        range(text, offset, utf16: false, paragraph: true) ?? 0..<0
    }

    public static func holds(_ range: NSRange, length: Int) -> Bool {
        loom_shown_holds(range.location, range.length, length)
    }

    public static func copy(in string: NSString, utf16 range: NSRange) -> String? {
        let length = string.length
        guard holds(range, length: length) else { return nil }
        let end = range.location + range.length
        return copied(string as String, range.location..<end, utf16: true)
    }

    public static func copy(in text: String, utf8 range: Range<Int>) -> String? {
        return copied(text, range, utf16: false)
    }
}
