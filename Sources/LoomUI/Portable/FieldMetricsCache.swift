import Foundation

final class FieldMetricsCache {
    typealias Metrics = (height: CGFloat, baseline: CGFloat)

    private struct Key: Hashable {
        let name: String
        let size: CGFloat
    }

    private let limit: Int
    private let lock = NSLock()
    private var known: [Key: Metrics] = [:]

    init(limit: Int = 64) { self.limit = limit }

    var count: Int { lock.withLock { known.count } }

    func metrics(name: String, size: CGFloat, measure: () -> Metrics?) -> Metrics? {
        let key = Key(name: name, size: size)
        if let found = lock.withLock({ known[key] }) { return found }
        guard let made = measure() else { return nil }
        lock.withLock {
            if known.count > limit { known.removeAll() }
            known[key] = made
        }
        return made
    }
}
