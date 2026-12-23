#if LOOM_PLATFORM_SERVICES
import Foundation
import PlatformServices

final class HostObservers {
    private let lock = NSLock()
    private var lastID = 0
    private var handlers: [Int: () -> Void] = [:]

    func add(_ handler: @escaping () -> Void) -> PlatformObservation {
        let id = lock.withLock { () -> Int in
            lastID += 1
            handlers[lastID] = handler
            return lastID
        }
        return PlatformBlockObservation { self.lock.withLock { self.handlers[id] = nil } }
    }

    func notify() {
        for handler in lock.withLock({ Array(handlers.values) }) { handler() }
    }
}
#endif
