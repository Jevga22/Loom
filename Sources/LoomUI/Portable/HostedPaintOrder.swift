import LoomCore

struct HostedPaintOrder {
    private(set) var ranks: [ObjectIdentifier: Int] = [:]

    init(from root: Element, hosts: (Element) -> Bool, isDrawn: (Element) -> Bool) {
        func walk(_ e: Element) {
            if hosts(e) { ranks[ObjectIdentifier(e)] = ranks.count }
            for child in Element.stackedByDepth(Self.siblings(of: e, isDrawn: isDrawn)) { walk(child) }
        }
        walk(root)
    }

    private static func siblings(of e: Element, isDrawn: (Element) -> Bool) -> [Element] {
        guard e.children.contains(where: { $0.kind.isTransparent && !isDrawn($0) && !$0.children.isEmpty }) else { return e.children }
        var flat: [Element] = []
        func collect(_ parent: Element) {
            for child in parent.children {
                if child.kind.isTransparent, !isDrawn(child), child.style.zIndex == 0 { collect(child) } else { flat.append(child) }
            }
        }
        collect(e)
        return flat
    }

    struct Neighbour<View> {
        private let rank: Int
        private var after: (rank: Int, view: View)?
        private var before: (rank: Int, view: View)?

        init(of rank: Int) { self.rank = rank }

        mutating func add(_ view: View, rank other: Int) {
            if other > rank {
                if other < (after?.rank ?? Int.max) { after = (other, view) }
            } else if other > (before?.rank ?? -1) {
                before = (other, view)
            }
        }

        var place: (view: View, above: Bool)? {
            if let after { return (after.view, false) }
            return before.map { ($0.view, true) }
        }
    }

    static func restacked<View: AnyObject>(_ current: [View], hosted: [(rank: Int, view: View)]) -> [View]? {
        guard hosted.count > 1 else { return nil }
        let wanted = hosted.sorted { $0.rank < $1.rank }
        let members = Set(wanted.map { ObjectIdentifier($0.view) })
        let slots = current.indices.filter { members.contains(ObjectIdentifier(current[$0])) }
        guard zip(slots, wanted).contains(where: { current[$0.0] !== $0.1.view }) else { return nil }
        var ordered = current
        for (slot, item) in zip(slots, wanted) { ordered[slot] = item.view }
        return ordered
    }
}
