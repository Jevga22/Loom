import Foundation

struct SectionPages {
    enum Placement {
        case detached
        case parked
        case page
    }

    private(set) var count: Int
    private(set) var selected: Int
    private(set) var order: [Int] = []
    private(set) var offset: CGFloat = 0
    private(set) var generation = 0
    private var parked: Int?
    private var stamps: [Int]

    init(count: Int, selected: Int) {
        self.count = max(1, count)
        self.selected = max(0, min(selected, self.count - 1))
        stamps = Array(repeating: 0, count: self.count)
    }

    var others: [Int] { order.filter { $0 != selected } }
    var distant: [Int] { order.filter { abs($0 - selected) > 1 } }

    func contains(_ index: Int) -> Bool { index >= 0 && index < count }
    func isAttached(_ index: Int) -> Bool { order.contains(index) }

    func placement(of index: Int) -> Placement {
        guard isAttached(index) else { return .detached }
        return parked == index ? .parked : .page
    }

    func frame(of index: Int, size: CGSize, rightToLeft: Bool) -> CGRect {
        let x = CGFloat(max(-1, min(1, index - selected))) * size.width + offset
        return CGRect(x: rightToLeft ? -x : x, y: 0, width: size.width, height: size.height)
    }

    func position(width: CGFloat) -> CGFloat { CGFloat(selected) - offset / width }

    func neighbor(towards delta: CGFloat) -> Int? {
        let index = delta > 0 ? selected - 1 : selected + 1
        return contains(index) ? index : nil
    }

    func target(width: CGFloat, velocity: CGFloat) -> Int {
        LoomPaging.target(selected: selected, offset: offset, width: width, velocity: velocity)
    }

    func slot(_ index: Int) -> String { "page:\(index):\(stamps[index])" }
    func index(ofSlot name: String) -> Int? { order.first { slot($0) == name } }

    mutating func replaceContent(at index: Int) { stamps[index] += 1 }

    mutating func attach(_ index: Int, parked: Bool) {
        if parked { self.parked = index }
        if index != selected, let position = order.firstIndex(of: selected) {
            order.insert(index, at: position)
        } else {
            order.append(index)
        }
    }

    mutating func detach(_ index: Int) {
        order.removeAll { $0 == index }
        if parked == index { parked = nil }
    }

    mutating func interrupt() { generation += 1 }

    mutating func beginSettle() -> Int {
        interrupt()
        parked = nil
        return generation
    }

    mutating func catchSettle(at shown: CGFloat?, rightToLeft: Bool) {
        _ = beginSettle()
        if let shown { offset = rightToLeft ? -shown : shown }
    }

    mutating func select(_ index: Int) -> Bool {
        guard index != selected else { return false }
        selected = index
        return true
    }

    mutating func center() { offset = 0 }

    mutating func restart(count: Int, selected: Int) {
        let generation = generation
        self = SectionPages(count: count, selected: selected)
        self.generation = generation
    }

    mutating func track(_ delta: CGFloat, width: CGFloat) -> Int? {
        offset = LoomPaging.offset(offset, adding: delta, selected: selected, count: count, width: width)
        if let neighbor = LoomPaging.neighbor(of: selected, offset: offset), !isAttached(neighbor) { return neighbor }
        parked = nil
        return nil
    }

    static func mounts(_ mounted: [Bool]) -> [(page: Int, above: Int)] {
        mounted.indices.compactMap { page in
            guard !mounted[page], let above = mounted[(page + 1)...].firstIndex(of: true) else { return nil }
            return (page, above)
        }
    }
}
