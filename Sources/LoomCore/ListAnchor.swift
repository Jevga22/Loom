import Foundation

package enum LoomListAnchor {
    package static func survivor(count: Int, inGrid: Bool, excluding moved: Set<ObjectIdentifier>, row: (Int) -> Element, at place: (Int) -> CGFloat?) -> (index: Int, y: CGFloat)? {
        func position(_ index: Int) -> CGFloat? { moved.contains(ObjectIdentifier(row(index))) ? nil : place(index) }
        if inGrid || count == 1 {
            for index in 0..<count {
                if let y = position(index) { return (index, y) }
            }
            return nil
        }
        return stablePosition(count: count, at: position).flatMap { index in position(index).map { (index, $0) } }
    }

    package static func stable(_ ranks: [Int?]) -> Int? {
        firstLongest(count: ranks.count, value: { ranks[$0] }, precedes: <)
    }

    package static func stablePosition(count: Int, at position: (Int) -> CGFloat?) -> Int? {
        firstLongest(count: count, value: position, precedes: <=)
    }

    private static func firstLongest<T>(count: Int, value: (Int) -> T?, precedes: (T, T) -> Bool) -> Int? {
        var first: Int?
        var previous: T?
        for i in 0..<count {
            guard let current = value(i) else { continue }
            if let previous, !precedes(previous, current) {
                return firstAfterReorder(count: count, value: value, precedes: precedes)
            }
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
            var low = 0, high = starts.count
            while low < high {
                let mid = (low + high) / 2
                if precedes(current, starts[mid]) { low = mid + 1 } else { high = mid }
            }
            if low == starts.count {
                starts.append(current)
            } else {
                starts[low] = current
            }
            if low == starts.count - 1 { first = i }
        }
        return first
    }
}
