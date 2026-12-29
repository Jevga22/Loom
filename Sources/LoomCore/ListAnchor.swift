import Foundation
import LoomGeometry

package enum LoomListAnchor {
    package static func stable(_ ranks: [Int?]) -> Int? {
        firstLongest(count: ranks.count, value: { ranks[$0] }, precedes: <)
    }

    private static func firstLongest<T>(count: Int, value: (Int) -> T?, precedes: (T, T) -> Bool) -> Int? {
        var first: Int?, previous: T?
        for i in 0..<count {
            guard let current = value(i) else { continue }
            if let previous, !precedes(previous, current) { return firstAfterReorder(count: count, value: value, precedes: precedes) }
            if first == nil { first = i }
            previous = current
        }
        return first
    }

    private static func firstAfterReorder<T>(count: Int, value: (Int) -> T?, precedes: (T, T) -> Bool) -> Int? {
        var starts: [T] = []
        starts.reserveCapacity(count)
        var first: Int?
        for i in (0..<count).reversed() {
            guard let current = value(i) else { continue }
            let low = starts.prefixEnd { precedes(current, $0) }
            if low == starts.count { starts.append(current) } else { starts[low] = current }
            if low == starts.count - 1 { first = i }
        }
        return first
    }
}
