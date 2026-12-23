import Foundation

enum LoomTextDropAction: Equatable {
    case none
    case copy
    case move
    case generic
}

struct LoomTextDropOffer {
    var copy = false
    var move = false
    var generic = false
}

enum LoomTextDrop {
    static func isInside(_ index: Int, dragged: NSRange?) -> Bool {
        guard let dragged else { return false }
        return index > dragged.location && index < NSMaxRange(dragged)
    }

    static func action(offer: LoomTextDropOffer, fromSelf: Bool) -> LoomTextDropAction {
        if fromSelf, offer.move { return .move }
        if offer.copy { return .copy }
        return offer.generic ? .generic : .none
    }

    static func movable(_ dragged: NSRange?, action: LoomTextDropAction, length: Int) -> NSRange? {
        guard action == .move, let dragged, NSMaxRange(dragged) <= length else { return nil }
        return dragged
    }

    static func index(_ index: Int, afterRemoving dragged: NSRange) -> Int {
        index >= NSMaxRange(dragged) ? index - dragged.length : index
    }

    static func removedAtTheEnd(_ dragged: NSRange?, movedAway: Bool, length: Int) -> NSRange? {
        guard movedAway, let dragged, NSMaxRange(dragged) <= length else { return nil }
        return dragged
    }
}
