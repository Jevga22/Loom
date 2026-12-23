import Foundation

final class LoomImageDeliveries {
    static let batchLimit = 12

    private struct Delivery {
        let order: Int
        let action: () -> Void
        let isVisible: () -> Bool
    }

    private let lock = NSLock()
    private let schedule: (@escaping () -> Void) -> Void
    private let commit: (@escaping () -> Void) -> Void
    private var waiting: [ObjectIdentifier: Delivery] = [:]
    private var scheduled = false
    private var order = 0

    init(schedule: @escaping (@escaping () -> Void) -> Void = { action in DispatchQueue.main.async { action() } },
         commit: @escaping (@escaping () -> Void) -> Void) {
        self.schedule = schedule
        self.commit = commit
    }

    var count: Int {
        lock.lock()
        defer { lock.unlock() }
        return waiting.count
    }

    func enqueue(_ work: LoomImageWork, _ action: @escaping () -> Void) {
        lock.lock()
        defer { lock.unlock() }
        guard !work.cancelled else { return }
        let id = ObjectIdentifier(work)
        let place = waiting[id]?.order ?? order
        if place == order { order += 1 }
        waiting[id] = Delivery(order: place, action: action, isVisible: { work.isVisible })
        if !scheduled {
            scheduled = true
            schedule { [weak self] in self?.drain() }
        }
    }

    func remove(_ work: LoomImageWork) {
        lock.lock()
        waiting[ObjectIdentifier(work)] = nil
        lock.unlock()
    }

    private func drain() {
        lock.lock()
        let ordered = waiting.sorted { $0.value.order < $1.value.order }.map { (id: $0.key, visible: $0.value.isVisible()) }
        let picked = (ordered.filter(\.visible) + ordered.filter { !$0.visible }).prefix(Self.batchLimit)
        let batch = picked.compactMap { waiting.removeValue(forKey: $0.id) }
        scheduled = !waiting.isEmpty
        if scheduled { schedule { [weak self] in self?.drain() } }
        lock.unlock()
        commit {
            for delivery in batch { delivery.action() }
        }
    }
}

final class LoomActionBatch {
    private let lock = NSLock()
    private let schedule: (@escaping () -> Void) -> Void
    private let commit: (@escaping () -> Void) -> Void
    private var actions: [() -> Void] = []

    init(schedule: @escaping (@escaping () -> Void) -> Void = { action in DispatchQueue.main.async { action() } },
         commit: @escaping (@escaping () -> Void) -> Void) {
        self.schedule = schedule
        self.commit = commit
    }

    func add(_ action: @escaping () -> Void) {
        lock.lock()
        actions.append(action)
        let first = actions.count == 1
        lock.unlock()
        if first { schedule { self.drain() } }
    }

    private func drain() {
        lock.lock()
        let batch = actions
        actions.removeAll(keepingCapacity: true)
        lock.unlock()
        commit {
            for action in batch { action() }
        }
    }
}

final class LoomImageWork {
    private let queue: OperationQueue
    private let deliveries: LoomImageDeliveries
    private let lock = NSLock()
    private var input: (() -> Void)?
    private var worker: Operation?
    private var stopped = false
    private var receivedFinal = false
    private var visible = true

    init(queue: OperationQueue, deliveries: LoomImageDeliveries) {
        self.queue = queue
        self.deliveries = deliveries
    }

    var isVisible: Bool {
        lock.lock()
        defer { lock.unlock() }
        return visible
    }

    var cancelled: Bool {
        lock.lock()
        defer { lock.unlock() }
        return stopped
    }

    func setVisible(_ value: Bool) {
        lock.lock()
        defer { lock.unlock() }
        guard visible != value else { return }
        visible = value
        worker?.queuePriority = Self.priority(visible: value)
    }

    func cancel() {
        lock.lock()
        stopped = true
        input = nil
        worker?.cancel()
        worker = nil
        lock.unlock()
        deliveries.remove(self)
    }

    func submit(final: Bool, _ transform: @escaping () -> Void) {
        lock.lock()
        defer { lock.unlock() }
        guard !stopped, !receivedFinal else { return }
        receivedFinal = final
        input = transform
        if worker == nil { scheduleWorker() }
    }

    func deliver(_ action: @escaping () -> Void) {
        deliveries.enqueue(self, action)
    }

    private static func priority(visible: Bool) -> Operation.QueuePriority { visible ? .veryHigh : .low }

    private func scheduleWorker() {
        let operation = BlockOperation { [weak self] in self?.run() }
        operation.queuePriority = Self.priority(visible: visible)
        worker = operation
        queue.addOperation(operation)
    }

    private func run() {
        lock.lock()
        let transform = input
        input = nil
        lock.unlock()
        transform?()
        lock.lock()
        defer { lock.unlock() }
        if input != nil {
            scheduleWorker()
        } else {
            worker = nil
        }
    }
}
