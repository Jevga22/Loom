import Foundation

public final class LoomPrefetchRelay<Item> {
    public enum Take {
        case ready(Item)
        case fetching
        case none
    }

    private let condition = NSCondition()
    private let queue: DispatchQueue
    private var ready: Item?
    private var fetching = false
    private var generation = 0

    public init(label: String) {
        queue = DispatchQueue(label: label, qos: .userInteractive)
    }

    public var holdsItem: Bool {
        condition.lock()
        defer { condition.unlock() }
        return ready != nil
    }

    public func take(patience: TimeInterval, where accepts: (Item) -> Bool) -> Take {
        condition.lock()
        if fetching, ready == nil, patience > 0 {
            let deadline = Date(timeIntervalSinceNow: patience)
            while fetching, ready == nil, condition.wait(until: deadline) {}
        }
        let item = ready
        ready = nil
        let busy = fetching
        condition.unlock()
        if let item, accepts(item) { return .ready(item) }
        return busy ? .fetching : .none
    }

    public func prefetch(_ make: @escaping () -> Item?) {
        condition.lock()
        guard !fetching, ready == nil else { condition.unlock(); return }
        fetching = true
        let issued = generation
        condition.unlock()
        queue.async { [weak self] in
            let item = make()
            guard let self else { return }
            self.condition.lock()
            self.fetching = false
            if issued == self.generation { self.ready = item }
            self.condition.broadcast()
            self.condition.unlock()
        }
    }

    public func reset() {
        condition.lock()
        ready = nil
        generation += 1
        condition.unlock()
    }
}
