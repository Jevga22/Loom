import Foundation

struct LoomTokenCaret: Equatable {
    private var selectsForward = false

    mutating func moved(from previous: NSRange?, to selection: NSRange) {
        selectsForward = previous?.location == selection.location
    }

    func character(in selection: NSRange, focused: Bool, length: Int) -> NSRange {
        let caret = focused ? (selectsForward ? selection.location + selection.length : selection.location) : 0
        return NSRange(location: max(0, caret - 1), length: min(length, 1))
    }

    static func lineWidth(text: CGFloat, visible width: CGFloat, padding: CGFloat) -> CGFloat {
        max(width, ceil(text) + 2 * padding)
    }

    static func offset(showing character: CGRect, padding: CGFloat, from offset: CGFloat, visible width: CGFloat, line: CGFloat) -> CGFloat {
        let left = character.minX - padding, right = left + (character.width + padding * 2)
        return min(max(0, min(left, max(offset, right - width))), line - width)
    }
}
