import Foundation

package struct LoomMenuSizing {
    package let scrolls: Bool
    package let size: CGSize

    package init(natural: CGSize, minWidth: CGFloat, maxHeight: CGFloat, screenHeight: CGFloat, entries: [LoomMenuEntry]) {
        let limit = entries.reduce(min(maxHeight, screenHeight - 200)) { limit, entry in
            guard let cap = entry.menuHeightLimit, cap > 0 else { return limit }
            return min(limit, cap)
        }
        scrolls = natural.height > limit
        size = CGSize(width: max(minWidth, natural.width), height: min(natural.height, limit))
    }
}

public enum LoomMenuSubtree {
    public static let openDelay = 0.157
    public static let closeDelay = 0.1

    public enum SubmenuFocus { case pointer, keyboard }
    public enum Activation: Equatable { case ignore, pick, submenu(SubmenuFocus) }

    public static func activation(_ entry: LoomMenuEntry, byMouse: Bool) -> Activation {
        guard entry.selectable, entry.enabled else { return .ignore }
        if entry.hasSubmenu, !(byMouse && entry.picksWithSubmenu) {
            return .submenu(byMouse ? .pointer : .keyboard)
        }
        return .pick
    }

    package final class SubmenuLoad {
        package let row: Int
        private let title: String
        private weak var source: AnyObject?
        private let keyboardRevision: Int

        package init(row: Int, entry: LoomMenuEntry, keyboardRevision: Int) {
            self.row = row
            title = entry.title
            source = entry.source
            self.keyboardRevision = keyboardRevision
        }

        package func accept(_ submenu: [LoomMenuEntry], in entries: [LoomMenuEntry], loading: inout SubmenuLoad?) -> Bool {
            guard loading === self else { return false }
            loading = nil
            return !submenu.isEmpty && entries.indices.contains(row) && entries[row].opensSubmenu(titled: title, from: source)
        }

        package func focus(keyboardRevision: Int, hovered: @autoclosure () -> Int?, selected: @autoclosure () -> Int?) -> SubmenuFocus? {
            if self.keyboardRevision == keyboardRevision, hovered() == row { return .pointer }
            return selected() == row ? .keyboard : nil
        }
    }

    package static func replaceSubmenu(_ list: inout [LoomMenuEntry], source: AnyObject, with entries: [LoomMenuEntry]) -> Bool {
        var found = false
        for index in list.indices {
            if list[index].source === source {
                list[index].submenu = entries
                found = true
            } else if !list[index].submenu.isEmpty, replaceSubmenu(&list[index].submenu, source: source, with: entries) {
                found = true
            }
        }
        return found
    }

    package struct Update {
        package var dismissFrom: Int?
        package var gainedSelected: Int?
        package var gainedHovered: Int?
        package var clearSelection = false
        package var clearHover = false
    }

    package static func update(entries: [LoomMenuEntry], previous: [LoomMenuEntry], index: Int, childRow: Int?, selected: Int?, hovered: Int?) -> Update {
        if entries.isEmpty, index > 0 { return Update(dismissFrom: index) }
        var plan = Update()
        if let row = childRow, row >= entries.count || !entries[row].opensSubmenu(titled: previous[row].title, from: previous[row].source) {
            plan.dismissFrom = index + 1
        }
        func gained(_ row: Int?) -> Int? {
            guard let row, row < entries.count, entries[row].hasSubmenu, entries[row].enabled else { return nil }
            return row < previous.count && previous[row].hasSubmenu ? nil : row
        }
        plan.gainedSelected = gained(selected)
        plan.gainedHovered = gained(hovered)
        if let selected { plan.clearSelection = selected >= entries.count || !entries[selected].selectable }
        if let hovered { plan.clearHover = hovered >= entries.count }
        return plan
    }

    package static func path(levels: some BidirectionalCollection<Int?>, row: Int) -> [Int] {
        var path = [row]
        for parent in levels.reversed() {
            guard let parent else { break }
            path.append(parent)
        }
        return path.reversed()
    }

    package enum Arm { case cancel, schedule(Int) }

    package static func arm(_ row: Int?, current: Int?, entries: [LoomMenuEntry], handlesHover: Bool) -> Arm? {
        guard current != row else { return nil }
        guard let row, handlesHover, entries.indices.contains(row), entries[row].hovers, entries[row].selectable, entries[row].enabled else { return .cancel }
        return .schedule(row)
    }

    package static func dismiss(from index: Int, count: Int, parentSelection: @autoclosure () -> Int?, parentRow: @autoclosure () -> Int?) -> Bool? {
        guard index > 0, index < count else { return nil }
        guard let row = parentRow() else { return false }
        return parentSelection() == row
    }

    public static func pointerRows(rects: (Int) -> CGRect?, entries: [LoomMenuEntry], at point: CGPoint, includingHighlight: Bool) -> (hovered: Int?, highlighted: Int?) {
        var hovered: Int?
        var highlighted: Int?
        for index in entries.indices where entries[index].selectable {
            guard let rect = rects(index) else { continue }
            if hovered == nil, rect.contains(point) { hovered = index }
            if includingHighlight, highlighted == nil, rect.insetBy(dx: 5, dy: 1).contains(point) {
                highlighted = index
            }
            if hovered != nil, !includingHighlight || highlighted != nil { break }
        }
        return (hovered, highlighted)
    }

    public struct PointerMove: Equatable {
        public var highlighted: Int?
        public var clearsSelection = false
        public var leavesSubmenu = false
        public var opening: Int?
    }

    public static func pointerMove(over rows: (hovered: Int?, highlighted: Int?), entries: [LoomMenuEntry], selected: Int?, childRow: Int?) -> PointerMove {
        var move = PointerMove(highlighted: rows.highlighted.flatMap { entries[$0].enabled ? $0 : nil }, leavesSubmenu: childRow != nil && childRow != rows.hovered)
        guard let hovered = rows.hovered, hovered != childRow else { return move }
        move.clearsSelection = selected != nil
        if entries[hovered].hasSubmenu, entries[hovered].enabled { move.opening = hovered }
        return move
    }
}
