import CLoomBridge

public struct LoomSectionStack<Item: AnyObject> {
    public private(set) var items: [Item] = []
    public private(set) var selectedIndex = 0

    public init() {}

    public mutating func select(_ index: Int) {
        selectedIndex = loom_nav_section(items.count, selectedIndex, index).select
    }

    public mutating func insert(_ item: Item, at index: Int) {
        selectedIndex = loom_nav_section(items.count, selectedIndex, index).insert
        items.insert(item, at: index)
    }

    public mutating func remove(at index: Int) -> Item {
        selectedIndex = loom_nav_section(items.count, selectedIndex, index).remove
        return items.remove(at: index)
    }

    public mutating func replace(at index: Int, with item: Item) {
        items[index] = item
    }

    public mutating func move(from: Int, to: Int) {
        let selected = items[selectedIndex]
        items.insert(items.remove(at: from), at: to)
        selectedIndex = items.firstIndex { $0 === selected } ?? 0
    }
}
