import Foundation
import Loom2DAtomics
import Synchronization
#if os(Windows)
import WinSDK

private func sched_yield() {
    _ = SwitchToThread()
}
#endif

package final class WorkerPool {
    package let maxWorkers = max(1, min(6, ProcessInfo.processInfo.activeProcessorCount / 2))
    private let name: String
    private let lock = NSLock()
    private var wake: [DispatchSemaphore] = []
    private var threads: [Thread] = []
    private var job: ((Int) -> Void)?
    private let exited = makeCounter()
    private let stages = StageSync()

    package init(name: String) {
        self.name = name
    }

    private func startIfNeeded() {
        guard threads.isEmpty, maxWorkers > 1 else { return }
        for i in 1..<maxWorkers {
            let semaphore = DispatchSemaphore(value: 0)
            wake.append(semaphore)
            let thread = Thread { [unowned self] in
                while true {
                    semaphore.wait()
                    self.job?(i)
                    _ = self.exited.increment()
                }
            }
            thread.name = "\(name) worker \(i)"
            thread.qualityOfService = .userInteractive
            thread.stackSize = 1 << 20
            threads.append(thread)
            thread.start()
        }
    }

    package func run(workers requested: Int, _ body: (Int, StageSync) -> Void) {
        let workers = min(requested, maxWorkers)
        if workers <= 1 {
            body(0, stages)
            return
        }
        lock.lock()
        defer { lock.unlock() }
        startIfNeeded()
        withoutActuallyEscaping(body) { b in
            stages.reset()
            job = { b($0, self.stages) }
            exited.reset()
            for i in 1..<workers { wake[i - 1].signal() }
            b(0, stages)
            var spins = 0
            while exited.load() < Int32(workers - 1) {
                spins += 1
                if spins < 256 { l2d_pause() } else { sched_yield() }
            }
            job = nil
        }
    }
}

private protocol Counter: AnyObject {
    func increment() -> Int32
    func load() -> Int32
    func reset()
}

@available(macOS 15, *)
private final class AtomicCounter: Counter {
    private let word = Atomic<Int32>(0)

    func increment() -> Int32 { word.wrappingAdd(1, ordering: .acquiringAndReleasing).oldValue }
    func load() -> Int32 { word.load(ordering: .acquiring) }
    func reset() { word.store(0, ordering: .releasing) }
}

private final class LockedCounter: Counter {
    private let lock = NSLock()
    private var word: Int32 = 0

    func increment() -> Int32 {
        lock.lock()
        defer { lock.unlock() }
        let old = word
        word += 1
        return old
    }

    func load() -> Int32 {
        lock.lock()
        defer { lock.unlock() }
        return word
    }

    func reset() {
        lock.lock()
        word = 0
        lock.unlock()
    }
}

private func makeCounter() -> Counter {
    if #available(macOS 15, *) { return AtomicCounter() }
    return LockedCounter()
}

package final class StageSync {
    private let next = makeCounter()
    private let completed = makeCounter()

    fileprivate func reset() {
        next.reset()
        completed.reset()
    }

    package func claim() -> Int {
        Int(next.increment())
    }

    package func barrier(target: Int32) {
        if completed.increment() == target - 1 { return }
        var spins = 0
        while completed.load() < target {
            spins += 1
            if spins < 256 { l2d_pause() } else { sched_yield() }
        }
    }
}

package struct StageRunner {
    @usableFromInline let sync: StageSync
    @usableFromInline let worker: Int
    @usableFromInline let workers: Int
    @usableFromInline var target: Int32 = 0

    package init(sync: StageSync, worker: Int, workers: Int) {
        self.sync = sync
        self.worker = worker
        self.workers = workers
    }

    @inlinable @inline(__always) package mutating func parallel(_ n: Int, block: Int, _ work: (Int, Int) -> Void) {
        if workers == 1 {
            if n > 0 { work(0, n) }
            return
        }
        let blocks = (n + block - 1) / block
        var b = worker
        while b < blocks {
            work(b * block, min(n, (b + 1) * block))
            b += workers
        }
        target += Int32(workers)
        sync.barrier(target: target)
    }

    @inlinable @inline(__always) package mutating func serial(_ work: () -> Void) {
        if worker == 0 { work() }
        if workers > 1 {
            target += Int32(workers)
            sync.barrier(target: target)
        }
    }

    @inlinable @inline(__always) package func distribute(_ n: Int, block: Int, _ work: (Int, Int) -> Void) {
        let blocks = (n + block - 1) / block
        while true {
            let b = sync.claim()
            if b >= blocks { return }
            work(b * block, min(n, (b + 1) * block))
        }
    }
}
