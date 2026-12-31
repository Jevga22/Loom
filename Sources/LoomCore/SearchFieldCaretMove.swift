import Foundation

public struct LoomSearchFieldCaretMove: Equatable {
    public let selection: NSRange
    public let anchor: Int?
    public let head: Int

    package static func step(of command: String) -> (right: Bool, extending: Bool)? {
        switch command {
        case "moveLeft:": (false, false)
        case "moveRight:": (true, false)
        case "moveLeftAndModifySelection:": (false, true)
        case "moveRightAndModifySelection:": (true, true)
        default: nil
        }
    }

    public init(from selection: NSRange, anchor: Int?, forward: Bool, extending: Bool, neighbor: (Int) -> Int?) {
        let start = selection.location, end = start + selection.length
        let fixed = anchor ?? (forward ? start : end), moving = fixed == start ? end : start
        let head = !extending && selection.length > 0 ? (forward ? end : start) : (neighbor(moving) ?? moving)
        self.selection = extending ? NSRange(location: min(fixed, head), length: abs(head - fixed)) : NSRange(location: head, length: 0)
        self.anchor = extending ? fixed : nil
        self.head = head
    }
}
