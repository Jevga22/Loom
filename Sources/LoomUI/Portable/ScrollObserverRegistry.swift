import LoomCore

enum LoomScrollObserverRegistry {
    typealias Entry = (id: Int, strips: Bool, observer: (Element) -> Void)

    @discardableResult
    static func add(
        nextId: inout Int,
        observers: inout [Entry],
        strips: Bool = false,
        observer: @escaping (Element) -> Void
    ) -> Int {
        nextId += 1
        var list: [Entry] = []
        swap(&list, &observers)
        list.append((nextId, strips, observer))
        swap(&list, &observers)
        return nextId
    }

    static func remove(id: Int, from observers: inout [Entry]) {
        var list: [Entry] = []
        swap(&list, &observers)
        list.removeAll { $0.id == id }
        swap(&list, &observers)
    }
}
