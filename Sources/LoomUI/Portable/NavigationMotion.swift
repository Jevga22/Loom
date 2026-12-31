import Foundation

public enum ViewControllerStyle: UInt8 {
    case push, pop, none

    init(_ code: UInt8) { self = Self(rawValue: code) ?? .none }
}

struct NavigationTransition: Equatable {
    let style: ViewControllerStyle, abortsSwipe: Bool, removesPrevious: Bool

    var animated: Bool { style != .none }

    init(_ requested: ViewControllerStyle, attached: Bool, swiping: Bool, leavesStack: Bool, keepLeft: CGFloat) {
        (style, abortsSwipe, removesPrevious) = (attached ? requested : .none, attached && (requested == .none || (requested == .push && swiping)), leavesStack || keepLeft > 0)
    }
}

enum NavigationTarget: Equatable {
    enum Action: String { case index, empty, close }

    case root, stay
    case screen(Int)

    init(_ action: Action, index: Int? = nil, depth: Int, locked: Bool, showsRoot: Bool) {
        let root = action == .close ? depth > 1 && !locked : action == .empty ? !showsRoot : depth > 1 && (index ?? 0) < 0 && !showsRoot
        self = root ? .root : index.flatMap { depth > 1 && $0 >= 0 && $0 < depth ? .screen($0) : nil } ?? .stay
    }
}
