import CLoomBridge
import Foundation

extension LoomTextEdit {
    private static let edges = try? NSRegularExpression(pattern: "\\b", options: .useUnicodeWordBoundaries)

    enum Boundary: UInt32 {
        case word = 1, step, dictionary, advance, doubleClick, before, after, erase, character, index, offset
    }

    func boundary(_ action: Boundary, _ offset: Int, forward: Bool = false, windows: Bool = false) -> Range<Int>? {
        var cuts: [Int] = []
        if action == .dictionary || action == .advance || action == .doubleClick, text.utf8.count != text.utf16.count {
            cuts = Self.edges?.matches(in: text, range: NSRange(location: 0, length: length)).map { $0.range.location } ?? []
        }
        let range = withEditor { id, bytes in
            loom_field_unit(id, bytes, bytes.count, cuts, cuts.count, max(0, offset), action.rawValue, forward, windows)
        }
        return range.start < 0 ? nil : range.start..<range.end
    }

    public func dictionaryWord(at offset: Int) -> Range<Int> { boundary(.dictionary, offset) ?? 0..<0 }

    public func dictionaryWord(from offset: Int, forward: Bool, on system: LoomSystem = .current) -> Int {
        boundary(.advance, offset, forward: forward, windows: system == .windows)?.lowerBound ?? offset
    }

    public func doubleClicked(at offset: Int) -> Range<Int>? { boundary(.doubleClick, offset) }
}
